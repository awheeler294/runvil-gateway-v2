//! The Gateway's HTTP side: every request passes the `Host` check (C-1.5,
//! S-3.5), finds its route or gets 404/405 without a key (S-4.16, S-4.17),
//! then, for routes for this computer only, the peer check (C-3.7), then the
//! key check where its route needs it (C-10.1, S-3.1). Every answer carries
//! `Content-Length` (C-2.2), except the progress event stream, which never
//! ends by itself (C-7.4).

mod admin;
mod auth;
mod error;
mod host;
mod routes;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::StatusCode;
use axum::http::header::HOST;
use axum::response::Response;

use crate::progress::Progress;
use crate::settings::ApiKey;
use crate::startup::stop::Stop;
use error::{ApiError, bare, method_not_allowed};
use routes::{Access, Found, find};

/// What every request is checked against, and what the routes answer
/// from.
#[derive(Debug)]
pub(crate) struct Gate {
    /// The port the Gateway listens on.
    pub(crate) port: u16,
    /// The bearer key.
    pub(crate) key: ApiKey,
    /// Whether the `Host` check applies: only while listening on a loopback
    /// address (C-1.5).
    pub(crate) check_host: bool,
    /// The progress summary (C-7.4).
    pub(crate) progress: Progress,
    /// The local models' states (S-10.1): `GET /v1/models` and
    /// `loading_models` (S-10.24).
    pub(crate) models: crate::llama::models::Models,
    /// Where `POST /shutdown` asks for the stop (C-3.7).
    pub(crate) stop: Stop,
}

/// The router serving every route of [`routes::ROUTES`]. Serve it with
/// the peer's address (`into_make_service_with_connect_info::<SocketAddr>`),
/// or routes for this computer only refuse every caller.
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
    if route.access == Access::ThisComputerKey && !from_this_computer(request) {
        return bare(StatusCode::FORBIDDEN);
    }
    if route.access != Access::Open
        && let Err(refusal) = auth::check(request.headers(), gate.key.as_str())
    {
        let error = match refusal {
            auth::Refusal::Missing => ApiError::missing_key(),
            auth::Refusal::Wrong => ApiError::wrong_key(),
        };
        return error.into_response();
    }
    (route.answer)(gate)
}

/// Whether the request's peer is a loopback address, an IPv4 one written
/// as IPv6 (`::ffff:127.0.0.1`) included. A request whose peer is not
/// known is not.
fn from_this_computer(request: &Request) -> bool {
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|ConnectInfo(peer)| peer.ip().to_canonical().is_loopback())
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

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use axum::body::Body;
    use axum::extract::{ConnectInfo, Request};
    use axum::http::StatusCode;

    use super::{Gate, answer};
    use crate::progress::Progress;
    use crate::settings::ApiKey;
    use crate::startup::stop::Stop;

    fn gate(check_host: bool) -> Gate {
        Gate {
            port: 8081,
            key: ApiKey::for_tests("the-key"),
            check_host,
            progress: Progress::new(),
            models: crate::llama::models::Models::new([], 0),
            stop: Stop::new(),
        }
    }

    fn shutdown_from(peer: Option<&str>) -> Request {
        let mut request = Request::post("/shutdown")
            .header("host", "127.0.0.1:8081")
            .header("authorization", "Bearer the-key")
            .body(Body::empty())
            .unwrap();
        if let Some(peer) = peer {
            let peer: SocketAddr = peer.parse().unwrap();
            request.extensions_mut().insert(ConnectInfo(peer));
        }
        request
    }

    #[test]
    fn shutdown_refuses_a_peer_on_another_computer_before_the_key() {
        let gate = gate(false);
        for peer in [
            Some("192.168.1.20:5000"),
            Some("[2001:db8::1]:5000"),
            Some("[::ffff:192.168.1.20]:5000"),
            None,
        ] {
            let answer = answer(&gate, &shutdown_from(peer));
            assert_eq!(answer.status(), StatusCode::FORBIDDEN, "{peer:?}");
            assert!(!*gate.stop.watch().borrow(), "{peer:?}");
        }
    }

    #[test]
    fn shutdown_from_this_computer_with_the_key_asks_for_the_stop() {
        for peer in ["127.0.0.1:5000", "[::1]:5000", "[::ffff:127.0.0.1]:5000"] {
            let gate = gate(true);
            let answer = answer(&gate, &shutdown_from(Some(peer)));
            assert_eq!(answer.status(), StatusCode::ACCEPTED, "{peer}");
            assert!(*gate.stop.watch().borrow(), "{peer}");
        }
    }
}
