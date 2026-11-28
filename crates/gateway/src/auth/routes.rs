//! The route the sign-in area signs up: `GET /auth?key=<key>` (C-8.3,
//! S-3.3), for callers on this computer only (C-10.4). It reads the key
//! from its query, never from the headers.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{CACHE_CONTROL, CONTENT_LENGTH, LOCATION, SET_COOKIE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use subtle::ConstantTimeEq as _;

use crate::http::Gate;
use crate::http::error::{ApiError, bare};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, secret};
use crate::http::registry::{Access, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static AUTH: Route = Route {
    method: "GET",
    pattern: "/auth",
    access: Access::ThisComputerRouteChecks,
    scope: Scope::None,
    handler: auth,
    lists_problems: false,
    doc: Operation {
        id: "sign_in_browser",
        description: "Signs a browser on this computer in to the Settings page: with the Gateway's key in the query it answers 302 to the page and sets the sign-in cookie. \
            With a missing or wrong key it answers 401 and sets no cookie. \
            The key travels in the address, so only the tray's Open Settings uses it; programs send the key in a header on each call instead.",
        tag: Tag::Access,
        marks: Marks::READ,
        path: &[],
        query: &[Parameter {
            name: "key",
            description: "The Gateway's key.",
            required: true,
            schema: secret,
            example: "the-gateways-key",
        }],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 302,
            description: "Signed in: sent to the Settings page with the sign-in cookie.",
            content: Content::Empty,
        }],
    },
};

/// Where a signed-in browser is sent: the page (S-3.3).
const PAGE: &str = "/config/";

/// `GET /auth?key=<key>`: with the Gateway's key, `302 Found` to the page
/// with `Cache-Control: no-store` and the sign-in cookie; with a missing or
/// wrong key, 401 `unauthorized` and no cookie (S-3.3).
fn auth(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { answer(&gate, &request) })
}

/// The answer to `GET /auth` (see [`auth`]).
fn answer(gate: &Gate, request: &Request) -> Response {
    let key = gate.key.as_str();
    let presented = super::query_value(request.uri().query().unwrap_or_default(), "key");
    match presented {
        None => ApiError::missing_key().into_response(),
        Some(presented) if !bool::from(presented.as_bytes().ct_eq(key.as_bytes())) => {
            ApiError::wrong_key().into_response()
        }
        // The cookie is ASCII letters, digits and `;= `, always a valid
        // header value; were it not, nothing is set.
        Some(_) => match HeaderValue::from_str(&gate.session.set_cookie(key)) {
            Ok(cookie) => signed_in(cookie),
            Err(_) => bare(StatusCode::INTERNAL_SERVER_ERROR),
        },
    }
}

/// The `302` to the page that sets `cookie`.
fn signed_in(cookie: HeaderValue) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::FOUND;
    let headers = response.headers_mut();
    headers.insert(LOCATION, HeaderValue::from_static(PAGE));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(SET_COOKIE, cookie);
    headers.insert(CONTENT_LENGTH, HeaderValue::from(0usize));
    response
}
