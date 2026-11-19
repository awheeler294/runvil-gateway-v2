//! Workshop's admin routes (C-7.1, C-7.2, C-7.4) and `POST /shutdown`
//! (C-3.7). The MVP always serves the profile `default` (PLAN.md, the
//! conductor's sprint-1 choice), and `/admin/status` has the contract's two
//! fields, `models` and `loading_models` (S-10.24).

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use serde::Serialize;

use super::Gate;
use super::error::{bare, json};
use crate::progress::{HEARTBEAT, Summary};
use crate::settings::PROFILE;

/// `GET /admin/profiles`'s body (C-7.1).
#[derive(Serialize)]
struct Profiles {
    profiles: [&'static str; 1],
}

/// `GET /admin/status`'s body: the contract's minimum (C-7.2) and
/// `models` and `loading_models` (S-10.24).
#[derive(Serialize)]
struct Status {
    profile: &'static str,
    progress: Summary,
    models: Vec<String>,
    loading_models: Vec<String>,
}

/// A JSON answer 200 with `body`.
fn ok_json(body: &impl Serialize) -> Response {
    json(StatusCode::OK, serde_json::to_vec(body).unwrap_or_default())
}

/// `GET /admin/profiles`: every profile, in order (C-7.1).
pub(super) fn profiles(_: &Gate) -> Response {
    ok_json(&Profiles {
        profiles: [PROFILE],
    })
}

/// `GET /admin/status`: the running profile and the progress summary
/// (C-7.2).
pub(super) fn status(gate: &Gate) -> Response {
    ok_json(&Status {
        profile: PROFILE,
        progress: gate.progress.snapshot(),
        models: gate.models.listed_ids(),
        loading_models: gate.models.loading_names(),
    })
}

/// `GET /admin/progress`: the progress event stream (C-7.4). It has no
/// `Content-Length`: it never ends by itself.
pub(super) fn progress(gate: &Gate) -> Response {
    let events = gate.progress.events(&gate.stop, HEARTBEAT);
    let mut response = Response::new(Body::from_stream(events));
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

/// `POST /shutdown`: 202 with an empty body (PLAN.md, the conductor's
/// sprint-1 choice), then the stop sequence (C-3.7, S-1.24, S-1.26).
pub(super) fn shutdown(gate: &Gate) -> Response {
    tracing::info!("POST /shutdown asked the Gateway to stop");
    gate.stop.request();
    bare(StatusCode::ACCEPTED)
}
