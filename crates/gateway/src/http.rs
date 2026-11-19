//! The Gateway's HTTP side: every request passes the `Host` check (C-1.5,
//! S-3.5), finds its route in the [`registry`] or gets 404/405 without a
//! key (S-4.16, S-4.17), then, for routes for this computer only, the peer
//! check (C-3.7), then the key check where its route needs it (C-10.1,
//! S-3.1), and is answered by its route's handler. Every answer carries
//! `Content-Length` (C-2.2), except event streams (the progress stream,
//! which never ends by itself, C-7.4, and streamed chat replies, which the
//! chat relay passes on as they arrive).
//!
//! This file and the registry name no area of the Gateway: each area signs
//! up its own routes (R-25), and `cargo xtask tidy` checks it.

mod auth;
pub(crate) mod error;
mod gate;
mod host;
pub(crate) mod registry;
mod routes;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::StatusCode;
use axum::http::header::HOST;
use axum::response::Response;

use error::{ApiError, bare, method_not_allowed};
pub(crate) use gate::Gate;
use registry::{Access, Found, Params, REFUSED_PATHS, ROUTES, Route, Table, TableError};

/// The Gateway's state and its route table.
#[derive(Debug)]
struct Served {
    gate: Arc<Gate>,
    table: Table,
}

/// The router serving every signed-up route ([`registry::ROUTES`]), or why
/// the route table cannot be built. Serve it with the peer's address
/// (`into_make_service_with_connect_info::<SocketAddr>`), or routes for
/// this computer only refuse every caller.
pub(crate) fn router(gate: Gate) -> Result<Router, TableError> {
    let table = Table::build(ROUTES.iter(), REFUSED_PATHS.iter().copied())?;
    let served = Served {
        gate: Arc::new(gate),
        table,
    };
    Ok(Router::new()
        .fallback(dispatch)
        .with_state(Arc::new(served)))
}

/// Answers one request.
async fn dispatch(State(served): State<Arc<Served>>, request: Request) -> Response {
    let method = request.method().as_str().to_owned();
    let path = request.uri().path().to_owned();
    let response = respond(&served, request).await;
    tracing::debug!("{method} {path} {}", response.status().as_u16());
    response
}

/// The answer to `request`: its route's, or the refusal.
async fn respond(served: &Served, mut request: Request) -> Response {
    match checked(&served.gate, &served.table, &request) {
        Err(refusal) => *refusal,
        Ok((route, params)) => {
            request.extensions_mut().insert(params);
            (route.handler)(Arc::clone(&served.gate), request).await
        }
    }
}

/// The route of `request`, with its named pieces, once it has passed the
/// checks, in the order they apply; else the refusal.
fn checked(
    gate: &Gate,
    table: &Table,
    request: &Request,
) -> Result<(&'static Route, Params), Box<Response>> {
    if gate.check_host && !host_admitted(request, gate.port) {
        return Err(Box::new(bare(StatusCode::FORBIDDEN)));
    }
    let method = request.method().as_str();
    let path = request.uri().path();
    let (route, params) = match table.find(method, path) {
        Found::Route(route, params) => (route, params),
        Found::Missing => return Err(Box::new(ApiError::route_not_found().into_response())),
        Found::MethodNotAllowed(allowed) => {
            return Err(Box::new(method_not_allowed(method, path, &allowed)));
        }
    };
    if route.access == Access::ThisComputerKey && !from_this_computer(request) {
        return Err(Box::new(bare(StatusCode::FORBIDDEN)));
    }
    if route.access != Access::Open
        && let Err(refusal) = auth::check(request.headers(), gate.key.as_str())
    {
        let error = match refusal {
            auth::Refusal::Missing => ApiError::missing_key(),
            auth::Refusal::Wrong => ApiError::wrong_key(),
        };
        return Err(Box::new(error.into_response()));
    }
    Ok((route, params))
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
#[path = "http-tests.rs"]
mod tests;
