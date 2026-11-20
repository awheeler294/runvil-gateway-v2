//! The routes the progress area signs up: `GET /admin/status` (C-7.2) and
//! the event stream `GET /admin/progress` (C-7.4). `/admin/status` has the
//! contract's minimum and `models` and `loading_models` (S-10.24).

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use serde::Serialize;

use super::{HEARTBEAT, Summary};
use crate::http::Gate;
use crate::http::error::json;
use crate::http::registry::{Access, ROUTES, Route};
use crate::settings::PROFILE;

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static STATUS: Route = Route {
    method: "GET",
    pattern: "/admin/status",
    access: Access::KeyOrCookie,
    handler: status,
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PROGRESS: Route = Route {
    method: "GET",
    pattern: "/admin/progress",
    access: Access::KeyOrCookie,
    handler: progress,
};

/// `GET /admin/status`'s body: the contract's minimum (C-7.2) and
/// `models` and `loading_models` (S-10.24).
#[derive(Serialize)]
struct Status {
    profile: &'static str,
    progress: Summary,
    models: Vec<String>,
    loading_models: Vec<String>,
}

/// `GET /admin/status`: the running profile and the progress summary
/// (C-7.2).
fn status(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let body = Status {
            profile: PROFILE,
            progress: gate.progress.snapshot(),
            models: gate.models.listed_ids(),
            loading_models: gate.models.loading_names(),
        };
        json(
            StatusCode::OK,
            serde_json::to_vec(&body).unwrap_or_default(),
        )
    })
}

/// `GET /admin/progress`: the progress event stream (C-7.4). It has no
/// `Content-Length`: it never ends by itself.
fn progress(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let events = gate.progress.events(&gate.stop, HEARTBEAT);
        let mut response = Response::new(Body::from_stream(events));
        let headers = response.headers_mut();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        response
    })
}
