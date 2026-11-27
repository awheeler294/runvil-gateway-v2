//! The Gateway's HTTP side: every request passes the `Host` check (C-1.5,
//! S-3.5; on the main listener only), finds its route in the [`registry`]
//! or gets 404/405 without a key (S-4.16, S-4.17), then, for routes for this
//! computer only, the peer check (C-3.7, C-10.4, S-3.4), then the cross-site
//! check, whatever key or cookie it carries (S-3.18), then the key check
//! where its route needs it (C-10.1, S-3.1), where the sign-in cookie counts
//! in place of the key (S-3.3) and, on the routes S-3.2 lists, loopback
//! trust in place of both (C-10.2), and is answered by its route's handler.
//! A request through the home-network listener (S-2.28) never counts as
//! from this computer, and the `Host` check does not apply to it. Where the
//! `Host` check does not apply, a `Host` that does not name this computer
//! is served but earns nothing: no origin is the Gateway's own and nothing
//! comes in without a key (D-137, [`host`]). Every answer carries
//! `Content-Length` (C-2.2), except event streams (the progress stream,
//! which never ends by itself, C-7.4, and streamed chat replies, which the
//! chat relay passes on as they arrive).
//!
//! This file and the registry name no area of the Gateway: each area signs
//! up its own routes (R-25), and `cargo xtask tidy` checks it.

pub(crate) mod body;
pub(crate) mod error;
mod gate;
pub(crate) mod host;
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

/// Which listener a request came through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Listener {
    /// The main listener, at `[server] bind` (C-1.2).
    Main,
    /// The home-network listener (S-2.28): a request through it counts as
    /// from another computer (S-3.4), so it always needs the key (C-10.2),
    /// and the `Host` check does not apply (S-3.5).
    HomeNetwork,
}

/// The Gateway's state, its route table and the listener served.
#[derive(Debug)]
struct Served {
    gate: Arc<Gate>,
    table: Table,
    listener: Listener,
}

/// The router serving every signed-up route ([`registry::ROUTES`]), or why
/// the route table cannot be built, for requests through `listener`.
/// Serve it with the peer's address in each request's extensions
/// (`ConnectInfo<SocketAddr>`), or routes for this computer only refuse
/// every caller.
pub(crate) fn router(gate: Arc<Gate>, listener: Listener) -> Result<Router, TableError> {
    let table = Table::build(ROUTES.iter(), REFUSED_PATHS.iter().copied())?;
    let served = Served {
        gate,
        table,
        listener,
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
    match checked(served, &request) {
        Err(refusal) => *refusal,
        Ok((route, params, credential)) => {
            request.extensions_mut().insert(params);
            request.extensions_mut().insert(credential);
            request.extensions_mut().insert(body::BodyLimit(
                served
                    .gate
                    .request_limit
                    .load(std::sync::atomic::Ordering::Relaxed),
            ));
            (route.handler)(Arc::clone(&served.gate), request).await
        }
    }
}

/// The route of `request`, with its named pieces and what let it in, once
/// it has passed the checks, in the order they apply; else the refusal.
fn checked(
    served: &Served,
    request: &Request,
) -> Result<(&'static Route, Params, Credential), Box<Response>> {
    let (gate, table) = (served.gate.as_ref(), &served.table);
    let main = served.listener == Listener::Main;
    if main && gate.check_host && !host_admitted(request, gate.port) {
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
            | Access::ThisComputerCookieOnly
            | Access::ThisComputerNoKey
            | Access::ThisComputerRouteChecks
    );
    let here = main && from_this_computer(request);
    let own_host = this_computer(served, request).own_host(request);
    if this_computer_only && !here {
        return Err(Box::new(bare(StatusCode::FORBIDDEN)));
    }
    // A route that lists its problems lists the request as a whole in its
    // key and cross-site refusals too (E-1.5).
    let refused = |error: ApiError| {
        let error = if route.lists_problems {
            error.structured()
        } else {
            error
        };
        Box::new(error.into_response())
    };
    trust::origin(request.headers(), own_host).map_err(refused)?;
    let caller = Caller { here, own_host };
    let admitted = match route.access {
        Access::Open | Access::ThisComputerRouteChecks => Ok(Credential::Nothing),
        Access::KeyOrCookie | Access::ThisComputerKeyOrCookie => {
            key_or_cookie(gate, request, caller)
        }
        Access::ThisComputerNoKey | Access::KeyOrLoopbackTrust => no_key(gate, request, caller),
        Access::ThisComputerCookieOnly => cookie_only(gate, request, caller),
    };
    let credential = admitted.map_err(refused)?;
    Ok((route, params, credential))
}

/// Where a request came from, as loopback trust needs it.
#[derive(Debug, Clone, Copy)]
struct Caller<'r> {
    /// Whether it came from this computer through the main listener.
    here: bool,
    /// Its `Host`, when that names this computer (D-137).
    own_host: Option<&'r [u8]>,
}

/// What names this computer for `request`: the main listener's port, or
/// the port the home-network listener was reached at, and the address the
/// request arrived at.
fn this_computer(served: &Served, request: &Request) -> host::ThisComputer {
    let arrived = request
        .extensions()
        .get::<host::Arrived>()
        .map(|host::Arrived(at)| *at);
    host::ThisComputer {
        port: match served.listener {
            Listener::Main => Some(served.gate.port),
            Listener::HomeNetwork => arrived.map(|at| at.port()),
        },
        own: arrived.map(|at| at.ip()),
    }
}

/// Admits a request with the key or the sign-in cookie (C-10.1, S-3.1,
/// S-3.3). A key that is presented is judged by itself: a wrong one is
/// refused whatever cookie comes with it. A request with neither is told
/// why loopback trust does not let it in (S-3.2).
fn key_or_cookie(
    gate: &Gate,
    request: &Request,
    caller: Caller<'_>,
) -> Result<Credential, ApiError> {
    let headers = request.headers();
    match key::check(headers, gate.key.as_str()) {
        Ok(()) => Ok(Credential::Key),
        Err(key::Refusal::Wrong) => Err(ApiError::wrong_key()),
        Err(key::Refusal::Missing) if gate.session.admits(headers, gate.key.as_str()) => {
            Ok(Credential::Cookie)
        }
        Err(key::Refusal::Missing) => Err(match trusted(gate, headers, caller) {
            Ok(()) => ApiError::keyless_refused(
                "This route needs the Gateway's API key: send Authorization: Bearer <key>, or open the Settings page from the tray.",
            ),
            Err(refusal) => refusal,
        }),
    }
}

/// Admits a request with the Settings page's sign-in cookie only (S-21.2):
/// a wrong key is refused as [`key_or_cookie`] refuses it, the right key
/// without the cookie with 403 `sign_in_required`, and a request with
/// neither as [`key_or_cookie`] tells it; loopback trust never admits.
fn cookie_only(gate: &Gate, request: &Request, caller: Caller<'_>) -> Result<Credential, ApiError> {
    let headers = request.headers();
    let wrong = key::check(headers, gate.key.as_str()) == Err(key::Refusal::Wrong);
    if !wrong && gate.session.admits(headers, gate.key.as_str()) {
        return Ok(Credential::Cookie);
    }
    key_or_cookie(gate, request, caller)?;
    Err(ApiError::sign_in_required())
}

/// Whether loopback trust lets in a request that presents no key and no
/// sign-in cookie (C-10.2, S-3.2): it is on, the request came from this
/// computer and its headers meet [`trust::keyless`]. Else the refusal with
/// S-3.2's message (S-3.1's while trust is off).
fn trusted(
    gate: &Gate,
    headers: &axum::http::HeaderMap,
    caller: Caller<'_>,
) -> Result<(), ApiError> {
    if !gate.trust_loopback {
        return Err(ApiError::missing_key());
    }
    if !caller.here {
        return Err(ApiError::keyless_refused(
            "An API key is required: the request did not come from this computer.",
        ));
    }
    trust::keyless(headers, caller.own_host)
}

/// Admits a request that presents no key and no sign-in cookie on the
/// conditions of loopback trust ([`trusted`]), or else as
/// [`key_or_cookie`]. Any `Authorization` or `x-api-key` header counts as
/// presenting a key.
fn no_key(gate: &Gate, request: &Request, caller: Caller<'_>) -> Result<Credential, ApiError> {
    let headers = request.headers();
    let presented = headers.contains_key(AUTHORIZATION) || headers.contains_key(key::X_API_KEY);
    if presented || gate.session.admits(headers, gate.key.as_str()) {
        return key_or_cookie(gate, request, caller);
    }
    trusted(gate, headers, caller).map(|()| Credential::Nothing)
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
pub(crate) mod tests;

#[cfg(test)]
#[path = "http-access-tests.rs"]
mod access_tests;

#[cfg(test)]
#[path = "http-origin-tests.rs"]
mod origin_tests;

#[cfg(test)]
#[path = "http-keyless-tests.rs"]
mod keyless_tests;

#[cfg(test)]
#[path = "http-routes-tests.rs"]
mod routes_tests;

#[cfg(test)]
#[path = "http-own-names-tests.rs"]
mod own_names_tests;
