//! The route of the token check (S-17.9): `POST /admin/hf/token/validate`,
//! this computer only, with the key or the sign-in cookie (S-3.4); the
//! cross-site check covers it (S-3.18). It takes no body: one sent is
//! ignored. Its whole run is bounded: 10 seconds for the call to Hugging
//! Face, or at most 30 seconds waiting for a check under way.

use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request};
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use super::Checked;
use crate::hf::TOKEN_PARAMETER;
use crate::http::Gate;
use crate::http::error::json;
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Tag, schema};
use crate::http::registry::{Access, Credential, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static VALIDATE: Route = Route {
    method: "POST",
    pattern: "/admin/hf/token/validate",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: validate,
    lists_problems: false,
    doc: Operation {
        id: "check_hf_token",
        description: "Says whether Hugging Face accepts a token: the X-Runvil-HF-Token header, else for the Settings page the Gateway's own token, else none (missing). \
            The status is missing, valid, invalid (Hugging Face refused it), rate_limited (with retry_after_seconds when known) or unavailable (no usable answer within 10 seconds). \
            Answers are remembered for a while, and each caller may reach Hugging Face 3 times an hour. It takes no body and changes nothing.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[TOKEN_PARAMETER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "What Hugging Face says of the token.",
            content: Content::Json {
                schema: schema::<Checked>,
                example: include_str!("../examples/check_hf_token.json"),
            },
        }],
    },
};

/// `POST /admin/hf/token/validate` (S-17.9).
fn validate(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let token = gate
        .hf
        .token(&parts.headers, parts.extensions.get::<Credential>());
    // Routes for this computer only always know their peer.
    let caller = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::V6(Ipv6Addr::UNSPECIFIED), |ConnectInfo(peer)| {
            peer.ip().to_canonical()
        });
    Box::pin(async move {
        let token = match token {
            Ok(token) => token,
            Err(error) => return error.into_response(),
        };
        let hf = &gate.hf;
        let answer = hf
            .checks
            .check(&hf.client, &hf.base_url, token, caller)
            .await;
        json(
            StatusCode::OK,
            serde_json::to_vec(&answer).unwrap_or_default(),
        )
    })
}
