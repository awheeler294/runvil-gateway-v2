//! The routes the progress area signs up: `GET /admin/status` (C-7.2) and
//! the event stream `GET /admin/progress` (C-7.4). `/admin/status` has the
//! contract's minimum, `models` and `loading_models` (S-10.24), and the
//! Gateway's `version` (S-4.14).

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;

use super::{HEARTBEAT, Summary};
use crate::http::Gate;
use crate::http::error::json;
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static STATUS: Route = Route {
    method: "GET",
    pattern: "/admin/status",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: status,
    lists_problems: false,
    doc: Operation {
        id: "get_status",
        description: "Reports the running profile, what the Gateway is busy with now, the models that can answer, the models still loading, and the Gateway's version. \
            It changes nothing. \
            To be told of each change as it happens rather than asking again, use stream_progress instead.",
        tag: Tag::Status,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The Gateway's status now.",
            content: Content::Json {
                schema: schema::<Status>,
                example: include_str!("examples/get_status.json"),
            },
        }],
    },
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
    scope: Scope::Read,
    handler: progress,
    lists_problems: false,
    doc: Operation {
        id: "stream_progress",
        description: "Opens a stream of server-sent events, each a progress summary (`busy` and `text`): one at once, then one each time it changes, with a heartbeat comment after each quiet spell. \
            It changes nothing, and the stream never ends by itself; close it when done. \
            For one reading without a stream, use get_status instead.",
        tag: Tag::Status,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The event stream.",
            content: Content::Text {
                media: "text/event-stream",
                example: "data: {\"busy\":true,\"text\":\"Loading Qwen3-8B-Q4_K_M\"}\n\n",
            },
        }],
    },
};

/// `GET /admin/status`'s body: the contract's minimum (C-7.2),
/// `models` and `loading_models` (S-10.24), and `version` (S-4.14).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "StatusReport")]
pub(crate) struct Status {
    /// The running profile's name, or null with no profile (C-7.2).
    profile: Option<String>,
    progress: Summary,
    models: Vec<String>,
    loading_models: Vec<String>,
    /// The Gateway's version, as `--version` gives it (S-4.14).
    version: &'static str,
}

/// `GET /admin/status`: the running profile and the progress summary
/// (C-7.2).
fn status(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let body = Status {
            profile: gate.profiles.running().map(str::to_owned),
            progress: gate.progress.snapshot(),
            models: gate.models.listed_ids(
                &gate.library.order(),
                &gate.chat.providers.get().models,
                &gate.library.aliases(),
            ),
            loading_models: gate
                .models
                .loading_names()
                .iter()
                .map(|name| crate::library::hide::public_name(name))
                .collect(),
            version: env!("CARGO_PKG_VERSION"),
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

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
