//! Requests through the public address's listener (S-3.22): they must
//! name the public address in `Host` (S-3.5) and come in with the key
//! only, the Gateway's or a named key, never the sign-in cookie or
//! loopback trust. An address that sent too many wrong keys is refused
//! before its key is looked at (the owner's decision 620,
//! `tunnel/tries.rs`).

use std::time::Instant;

use axum::extract::Request;
use axum::http::HeaderValue;
use axum::http::header::HOST;
use axum::response::Response;

use super::Gate;
use super::error::ApiError;
use super::key;
use super::registry::Credential;

/// Whether a request through the public address's listener names the
/// public address while it runs: every `Host` header, and the authority of
/// an absolute request target, must, and there must be at least one (S-3.5,
/// S-3.22).
pub(super) fn host(request: &Request, gate: &Gate) -> bool {
    let authority = request.uri().authority().map(|at| at.as_str().as_bytes());
    let hosts = request
        .headers()
        .get_all(HOST)
        .iter()
        .map(HeaderValue::as_bytes);
    let mut named = false;
    for name in authority.into_iter().chain(hosts) {
        named = true;
        if !gate.tunnel.admits_host(name) {
            return false;
        }
    }
    named
}

/// Admits a request through the public address's listener with the key
/// only (S-3.1, S-3.16, S-3.22), unless its caller is locked for too many
/// wrong keys: then 429 `too_many_wrong_keys`, whatever key it carries.
/// A refused key counts against its caller; a valid one forgets the
/// caller's failures (decision 620).
pub(super) fn key_only(gate: &Gate, request: &Request) -> Result<Credential, Box<Response>> {
    let tries = gate.tunnel.tries();
    let now = Instant::now();
    let caller = tries
        .admit(request.headers(), now)
        .map_err(|left| Box::new(ApiError::too_many_wrong_keys(left).into_response()))?;
    match judged(gate, request) {
        Ok(credential) => {
            tries.succeeded(caller, now);
            Ok(credential)
        }
        Err(error) => {
            if let Some(length) = tries.failed(caller, now) {
                tracing::warn!(
                    "too many wrong API keys through the public address from {caller}: locked for {} seconds",
                    length.as_secs()
                );
            }
            Err(Box::new(error.into_response()))
        }
    }
}

/// What the key a request presents lets in, or the 401.
fn judged(gate: &Gate, request: &Request) -> Result<Credential, ApiError> {
    match super::judge_key(gate, request.headers()) {
        Ok(credential) => Ok(credential),
        Err(key::Refusal::Wrong) => Err(ApiError::wrong_key()),
        Err(key::Refusal::Expired) => Err(ApiError::expired_key()),
        Err(key::Refusal::Missing) => Err(ApiError::missing_key()),
    }
}
