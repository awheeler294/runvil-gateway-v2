//! The Gateway's HTTP side: every request passes the `Host` check (C-1.5,
//! S-3.5), finds its route or gets 404/405 without a key (S-4.16, S-4.17),
//! then the key check where its route needs it (C-10.1, S-3.1). Every
//! answer carries `Content-Length` (C-2.2).

mod auth;
mod error;
mod host;
mod routes;

use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::HOST;
use axum::response::Response;

use crate::settings::ApiKey;
use error::{ApiError, bare, method_not_allowed};
use routes::{Access, Found, find};

/// What every request is checked against.
#[derive(Debug)]
pub(crate) struct Gate {
    /// The port the Gateway listens on.
    pub(crate) port: u16,
    /// The bearer key.
    pub(crate) key: ApiKey,
    /// Whether the `Host` check applies: only while listening on a loopback
    /// address (C-1.5).
    pub(crate) check_host: bool,
}

/// The router serving every route of [`routes::ROUTES`].
pub(crate) fn router(gate: Gate) -> Router {
    Router::new().fallback(dispatch).with_state(Arc::new(gate))
}

/// Answers one request.
async fn dispatch(State(gate): State<Arc<Gate>>, request: Request) -> Response {
    let method = request.method().as_str().to_owned();
    let path = request.uri().path().to_owned();
    let response = answer(&gate, &request);
    tracing::debug!("{method} {path} {}", response.status().as_u16());
    response
}

/// The answer to `request`, in the order the checks apply.
fn answer(gate: &Gate, request: &Request) -> Response {
    if gate.check_host && !host_admitted(request, gate.port) {
        return bare(StatusCode::FORBIDDEN);
    }
    let method = request.method().as_str();
    let path = request.uri().path();
    let route = match find(method, path) {
        Found::Route(route) => route,
        Found::Missing => return ApiError::route_not_found().into_response(),
        Found::MethodNotAllowed(allowed) => return method_not_allowed(method, path, &allowed),
    };
    if route.access == Access::Key
        && let Err(refusal) = auth::check(request.headers(), gate.key.as_str())
    {
        let error = match refusal {
            auth::Refusal::Missing => ApiError::missing_key(),
            auth::Refusal::Wrong => ApiError::wrong_key(),
        };
        return error.into_response();
    }
    (route.answer)()
}

/// Whether the request names this computer: every `Host` header, and the
/// authority of an absolute request target, must be admitted, and there
/// must be at least one.
fn host_admitted(request: &Request, port: u16) -> bool {
    let mut named = false;
    if let Some(authority) = request.uri().authority() {
        named = true;
        if !host::admitted(authority.as_str().as_bytes(), port) {
            return false;
        }
    }
    for value in request.headers().get_all(HOST) {
        named = true;
        if !host::admitted(value.as_bytes(), port) {
            return false;
        }
    }
    named
}
