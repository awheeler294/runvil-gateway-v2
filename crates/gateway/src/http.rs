//! The Gateway's HTTP side: every request passes the `Host` check (C-1.5,
//! S-3.5), finds its route in the [`registry`] or gets 404/405 without a
//! key (S-4.16, S-4.17), then, for routes for this computer only, the peer
//! check (C-3.7, C-10.4), then the cross-site check, whatever key or cookie
//! it carries (S-3.18), then the key check where its route needs it
//! (C-10.1, S-3.1), where the sign-in cookie counts in place of the key
//! (S-3.3) and, on the page's routes, loopback trust in place of both
//! (C-10.2, S-3.2), and is answered by its route's handler. Every answer carries
//! `Content-Length` (C-2.2), except event streams (the progress stream,
//! which never ends by itself, C-7.4, and streamed chat replies, which the
//! chat relay passes on as they arrive).
//!
//! This file and the registry name no area of the Gateway: each area signs
//! up its own routes (R-25), and `cargo xtask tidy` checks it.

pub(crate) mod body;
pub(crate) mod error;
mod gate;
mod host;
mod key;
pub(crate) mod registry;
mod routes;
pub(crate) mod trust;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::StatusCode;
use axum::http::header::{AUTHORIZATION, HOST};
use axum::response::Response;

use error::{ApiError, bare, method_not_allowed};
pub(crate) use gate::Gate;
use registry::{
    Access, Credential, Found, Params, REFUSED_PATHS, ROUTES, Route, Table, TableError,
};

/// The Gateway's state and its route table.
#[derive(Debug)]
struct Served {
    gate: Arc<Gate>,
    table: Table,
}

/// The router serving every signed-up route ([`registry::ROUTES`]), or why
/// the route table cannot be built. Serve it with the peer's address in
/// each request's extensions (`ConnectInfo<SocketAddr>`), or routes for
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
        Ok((route, params, credential)) => {
            request.extensions_mut().insert(params);
            request.extensions_mut().insert(credential);
            request
                .extensions_mut()
                .insert(body::BodyLimit(served.gate.request_limit));
            (route.handler)(Arc::clone(&served.gate), request).await
        }
    }
}

/// The route of `request`, with its named pieces and what let it in, once
/// it has passed the checks, in the order they apply; else the refusal.
fn checked(
    gate: &Gate,
    table: &Table,
    request: &Request,
) -> Result<(&'static Route, Params, Credential), Box<Response>> {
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
    let this_computer_only = matches!(
        route.access,
        Access::ThisComputerKeyOrCookie
            | Access::ThisComputerNoKey
            | Access::ThisComputerRouteChecks
    );
    if this_computer_only && !from_this_computer(request) {
        return Err(Box::new(bare(StatusCode::FORBIDDEN)));
    }
    trust::origin(request.headers()).map_err(|error| Box::new(error.into_response()))?;
    let admitted = match route.access {
        Access::Open | Access::ThisComputerRouteChecks => Ok(Credential::Nothing),
        Access::KeyOrCookie | Access::ThisComputerKeyOrCookie => key_or_cookie(gate, request),
        Access::ThisComputerNoKey => no_key(gate, request),
    };
    let credential = admitted.map_err(|error| Box::new(error.into_response()))?;
    Ok((route, params, credential))
}

/// Admits a request with the key or the sign-in cookie (C-10.1, S-3.1,
/// S-3.3). A key that is presented is judged by itself: a wrong one is
/// refused whatever cookie comes with it.
fn key_or_cookie(gate: &Gate, request: &Request) -> Result<Credential, ApiError> {
    let headers = request.headers();
    match key::check(headers, gate.key.as_str()) {
        Ok(()) => Ok(Credential::Key),
        Err(key::Refusal::Wrong) => Err(ApiError::wrong_key()),
        Err(key::Refusal::Missing) if gate.session.admits(headers, gate.key.as_str()) => {
            Ok(Credential::Cookie)
        }
        Err(key::Refusal::Missing) => Err(ApiError::missing_key()),
    }
}

/// Admits a request from this computer that presents no key on the
/// conditions of loopback trust (C-10.2, S-3.2), or else as
/// [`key_or_cookie`]. Any `Authorization` or `x-api-key` header counts as
/// presenting a key.
fn no_key(gate: &Gate, request: &Request) -> Result<Credential, ApiError> {
    let headers = request.headers();
    let presented = headers.contains_key(AUTHORIZATION) || headers.contains_key(key::X_API_KEY);
    if presented || gate.session.admits(headers, gate.key.as_str()) {
        return key_or_cookie(gate, request);
    }
    trust::keyless(headers).map(|()| Credential::Nothing)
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

#[cfg(test)]
#[path = "http-access-tests.rs"]
mod access_tests;

#[cfg(test)]
#[path = "http-origin-tests.rs"]
mod origin_tests;
