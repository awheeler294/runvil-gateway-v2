//! The Gateway's HTTP side: every request passes the `Host` check (C-1.5,
//! S-3.5; on the main listener only), finds its route in the [`registry`]
//! or gets 404/405 without a key (S-4.16, S-4.17), then, for routes for this
//! computer only, the peer check (C-3.7, C-10.4, S-3.4), then the cross-site
//! check, whatever key or cookie it carries (S-3.18), which also lets
//! through the websites the owner allows (S-3.19: their preflight
//! `OPTIONS` answers 204 after the peer check), then the key check
//! where its route needs it (C-10.1, S-3.1), where a named key counts as the
//! Gateway's key ([`key`], S-3.16), the sign-in cookie counts in place of
//! the key (S-3.3) and, on the routes S-3.2 lists, loopback trust in place
//! of both (C-10.2); the identity proof needs none of them from this
//! computer (S-3.17, decision 619); then a named key's scope ([`scope`],
//! E-1.18). It is then answered by its route's handler.
//! A request through the home-network listener (S-2.28) never counts as
//! from this computer, and the `Host` check does not apply to it. Where the
//! `Host` check does not apply, a `Host` that does not name this computer
//! is served but earns nothing: no origin is the Gateway's own and nothing
//! comes in without a key (D-137, [`host`]). A request through the public
//! address's listener (S-3.22) must name the public address in `Host`,
//! never counts as from this computer and comes in with the key only.
//! Every answer carries
//! `Content-Length` (C-2.2), except event streams (the progress stream,
//! which never ends by itself, C-7.4, and streamed chat replies, which the
//! chat relay passes on as they arrive). Every answer also carries the
//! security headers (S-3.20) and, only for a listed website, its
//! cross-site permission (S-3.19, [`sites`]).
//!
//! This file and the registry name no area of the Gateway: each area signs
//! up its own routes (R-25), and `cargo xtask tidy` checks it.

pub(crate) mod body;
pub(crate) mod error;
mod gate;
pub(crate) mod host;
pub(crate) mod key;
pub(crate) mod registry;
mod routes;
mod scope;
pub(crate) mod sites;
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
use trust::Site;

/// Which listener a request came through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Listener {
    /// The main listener, at `[server] bind` (C-1.2).
    Main,
    /// The home-network listener (S-2.28): a request through it counts as
    /// from another computer (S-3.4), so it always needs the key (C-10.2),
    /// and the `Host` check does not apply (S-3.5).
    HomeNetwork,
    /// The public address's own listener (S-3.22): a request through it
    /// counts as from another computer, always needs the key, never the
    /// sign-in cookie or loopback trust, and must name the public address in
    /// `Host` (S-3.5).
    Public,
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

/// The answer to `request`: its route's, or the refusal, or a listed
/// website's preflight; each with the security headers (S-3.20) and, for a
/// listed website, its cross-site permission (S-3.19), which a route's own
/// answer never carries (S-3.12).
async fn respond(served: &Served, mut request: Request) -> Response {
    let site = {
        let own_host = this_computer(served, &request).own_host(&request);
        let public = |origin: &[u8]| served.gate.tunnel.is_origin(origin);
        trust::origin(
            request.headers(),
            own_host,
            &served.gate.allowed_sites,
            &public,
        )
    };
    // No cross-site permission is given through the public address.
    let listed = match &site {
        _ if served.listener == Listener::Public => None,
        Ok(Site::Listed(origin)) => Some(origin.clone()),
        _ => None,
    };
    let mut response = match checked(served, &request, site) {
        Err(answer) => *answer,
        Ok((route, params, credential)) => {
            // A named key that is let in was used (E-1.17); its name goes
            // with the request, for who staged a change (E-1.15).
            if let Credential::NamedKey(id, _) = credential
                && let Some(name) = served.gate.named_keys.note_use(id)
            {
                request.extensions_mut().insert(key::KeyName(name));
            }
            request.extensions_mut().insert(params);
            request.extensions_mut().insert(credential);
            request.extensions_mut().insert(body::BodyLimit(
                served
                    .gate
                    .request_limit
                    .load(std::sync::atomic::Ordering::Relaxed),
            ));
            let mut response = (route.handler)(Arc::clone(&served.gate), request).await;
            sites::strip(response.headers_mut());
            response
        }
    };
    sites::finish(response.headers_mut(), listed.as_ref());
    response
}

/// The route of `request`, with its named pieces and what let it in, once
/// it has passed the checks, in the order they apply; else the refusal, or
/// the answer to a listed website's preflight. `site` is the cross-site
/// check's finding (S-3.18).
fn checked(
    served: &Served,
    request: &Request,
    site: Result<Site, ApiError>,
) -> Result<(&'static Route, Params, Credential), Box<Response>> {
    let (gate, table) = (served.gate.as_ref(), &served.table);
    let main = served.listener == Listener::Main;
    if main && gate.check_host && !host_admitted(request, gate.port) {
        return Err(Box::new(bare(StatusCode::FORBIDDEN)));
    }
    let public = served.listener == Listener::Public;
    if public && !public_host(request, gate) {
        return Err(Box::new(bare(StatusCode::FORBIDDEN)));
    }
    // Through the public address the key comes first, before any route is
    // looked for: without it every path and method is the 401, and there
    // is no preflight (S-3.22; the owner's rule for 18.5).
    let keyed = if public {
        Some(key_only(gate, request).map_err(|error| Box::new(error.into_response()))?)
    } else {
        None
    };
    let method = request.method().as_str();
    let path = request.uri().path();
    let here = main && from_this_computer(request);
    if method == "OPTIONS"
        && !public
        && matches!(site, Ok(Site::Listed(_)))
        && let Some(answer) = preflight(table, path, here)
    {
        return Err(Box::new(answer));
    }
    let (route, params) = match table.find(method, path) {
        Found::Route(route, params) => (route, params),
        Found::Missing => return Err(Box::new(ApiError::route_not_found().into_response())),
        Found::MethodNotAllowed(allowed) => {
            return Err(Box::new(method_not_allowed(method, path, &allowed)));
        }
    };
    let own_host = this_computer(served, request).own_host(request);
    if route.access.for_this_computer_only() && !here {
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
    let site = site.map_err(refused)?;
    let caller = Caller {
        here,
        own_host,
        listed: matches!(site, Site::Listed(_) | Site::Public),
    };
    let admitted = match route.access {
        _ if let Some(credential) = keyed => Ok(credential),
        Access::Open | Access::ThisComputerRouteChecks => Ok(Credential::Nothing),
        Access::KeyOrCookie | Access::ThisComputerKeyOrCookie => {
            key_or_cookie(gate, request, caller)
        }
        Access::ThisComputerNoKey | Access::KeyOrLoopbackTrust => no_key(gate, request, caller),
        Access::ThisComputerKeyless => keyless_here(gate, request, caller),
        Access::ThisComputerCookieOnly => cookie_only(gate, request, caller),
    };
    let credential = admitted.map_err(refused)?;
    scope::check(route, credential, request.uri().query().unwrap_or_default()).map_err(refused)?;
    Ok((route, params, credential))
}

/// Where a request came from, as loopback trust needs it.
#[derive(Debug, Clone, Copy)]
struct Caller<'r> {
    /// Whether it came from this computer through the main listener.
    here: bool,
    /// Its `Host`, when that names this computer (D-137).
    own_host: Option<&'r [u8]>,
    /// Whether it came from a website on the allow-list (S-3.19): then
    /// only the key lets it in, never the sign-in cookie or loopback trust.
    listed: bool,
}

/// The answer to a preflight `OPTIONS` from a listed website for `path`
/// (S-3.19): 204, but a path with a route for this computer only still
/// gives another computer (`here` false) its bare 403 (S-3.4); `None`
/// when no route serves `path`, which is then not found (S-4.16, S-4.17).
fn preflight(table: &Table, path: &str, here: bool) -> Option<Response> {
    let routes: Vec<&Route> = ["GET", "POST", "PUT", "PATCH", "DELETE"]
        .into_iter()
        .filter_map(|method| match table.find(method, path) {
            Found::Route(route, _) => Some(route),
            Found::Missing | Found::MethodNotAllowed(_) => None,
        })
        .collect();
    if routes.is_empty() {
        return None;
    }
    if !here
        && routes
            .iter()
            .any(|route| route.access.for_this_computer_only())
    {
        return Some(bare(StatusCode::FORBIDDEN));
    }
    Some(sites::preflight())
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
            Listener::Public => None,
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
    match judge_key(gate, headers) {
        Ok(credential) => Ok(credential),
        Err(key::Refusal::Wrong) => Err(ApiError::wrong_key()),
        Err(key::Refusal::Expired) => Err(ApiError::expired_key()),
        Err(key::Refusal::Missing) if signed_in(gate, headers, caller) => Ok(Credential::Cookie),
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
    let wrong = matches!(
        judge_key(gate, headers),
        Err(key::Refusal::Wrong | key::Refusal::Expired)
    );
    if !wrong && signed_in(gate, headers, caller) {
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
    // A listed website's origin is never the Gateway's own, so it never
    // meets these conditions (S-3.19).
    trust::keyless(headers, caller.own_host)
}

/// Admits a request that presents no key and no sign-in cookie on the
/// conditions of loopback trust ([`trusted`]), or else as
/// [`key_or_cookie`]. Any `Authorization` or `x-api-key` header counts as
/// presenting a key.
fn no_key(gate: &Gate, request: &Request, caller: Caller<'_>) -> Result<Credential, ApiError> {
    let headers = request.headers();
    let presented = headers.contains_key(AUTHORIZATION) || headers.contains_key(key::X_API_KEY);
    if presented || signed_in(gate, headers, caller) {
        return key_or_cookie(gate, request, caller);
    }
    trusted(gate, headers, caller).map(|()| Credential::Nothing)
}

/// Admits a request from this computer with no credential at all, whatever
/// `[server] trust_loopback` says (S-3.17, decision 619); a key or the
/// sign-in cookie that it presents is judged as [`key_or_cookie`] judges
/// it, and a listed website must send the key (S-3.19).
fn keyless_here(
    gate: &Gate,
    request: &Request,
    caller: Caller<'_>,
) -> Result<Credential, ApiError> {
    let headers = request.headers();
    let presented = headers.contains_key(AUTHORIZATION) || headers.contains_key(key::X_API_KEY);
    if presented || caller.listed || signed_in(gate, headers, caller) {
        return key_or_cookie(gate, request, caller);
    }
    Ok(Credential::Nothing)
}

/// What the key a request presents is: the Gateway's (C-10.1), a named
/// key (S-3.16), or why it is refused.
fn judge_key(gate: &Gate, headers: &axum::http::HeaderMap) -> Result<Credential, key::Refusal> {
    key::check(headers, gate.key.as_str(), |presented| {
        gate.named_keys.judge(presented)
    })
}

/// Admits a request through the public address's listener with the key
/// only, the Gateway's or a named key (S-3.1, S-3.16): never the sign-in
/// cookie or loopback trust (S-3.22).
fn key_only(gate: &Gate, request: &Request) -> Result<Credential, ApiError> {
    match judge_key(gate, request.headers()) {
        Ok(credential) => Ok(credential),
        Err(key::Refusal::Wrong) => Err(ApiError::wrong_key()),
        Err(key::Refusal::Expired) => Err(ApiError::expired_key()),
        Err(key::Refusal::Missing) => Err(ApiError::missing_key()),
    }
}

/// Whether a request through the public address's listener names the
/// public address while it runs: every `Host` header, and the authority of
/// an absolute request target, must, and there must be at least one (S-3.5,
/// S-3.22).
fn public_host(request: &Request, gate: &Gate) -> bool {
    let authority = request.uri().authority().map(|at| at.as_str().as_bytes());
    let hosts = request
        .headers()
        .get_all(HOST)
        .iter()
        .map(axum::http::HeaderValue::as_bytes);
    let mut named = false;
    for name in authority.into_iter().chain(hosts) {
        named = true;
        if !gate.tunnel.admits_host(name) {
            return false;
        }
    }
    named
}

/// Whether `headers` carry the sign-in cookie, as the page sends it (S-3.3);
/// never for a request from a listed website (S-3.19).
fn signed_in(gate: &Gate, headers: &axum::http::HeaderMap, caller: Caller<'_>) -> bool {
    !caller.listed && gate.session.admits(headers, gate.key.as_str())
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

#[cfg(test)]
#[path = "http-public-tests.rs"]
mod public_tests;
