//! The route `http` itself signs up: `GET /health` (C-2.1).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;

use super::Gate;
use super::error::json;
use super::registry::operation::{Answer, Content, Marks, Operation, Tag, schema};
use super::registry::{Access, ROUTES, Route, Scope, now};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static HEALTH: Route = Route {
    method: "GET",
    pattern: "/health",
    access: Access::Open,
    scope: Scope::None,
    handler: health,
    lists_problems: false,
    doc: Operation {
        id: "check_health",
        description: "Says the Gateway is running and answering, with no key needed. \
            It changes nothing and does not say whether any model is loaded. \
            To learn which models can answer, use list_models or get_status instead.",
        tag: Tag::Running,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The Gateway is running.",
            content: Content::Json {
                schema: schema::<Health>,
                example: include_str!("examples/check_health.json"),
            },
        }],
    },
};

/// `GET /health`'s body (C-2.1).
#[derive(Serialize, JsonSchema)]
pub(crate) struct Health {
    /// Always `ok`.
    status: &'static str,
}

/// `GET /health`: `{"status":"ok"}` (C-2.1; the owner's sprint-1 answer).
fn health(_: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    let body = serde_json::to_vec(&Health { status: "ok" }).unwrap_or_default();
    now(json(StatusCode::OK, body))
}
