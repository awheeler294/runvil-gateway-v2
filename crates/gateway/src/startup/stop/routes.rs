//! The route the stop signs up: `POST /shutdown` (C-3.7), for callers on
//! this computer with the key or the sign-in cookie.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use crate::http::Gate;
use crate::http::error::bare;
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Tag};
use crate::http::registry::{Access, ROUTES, Route};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static SHUTDOWN: Route = Route {
    method: "POST",
    pattern: "/shutdown",
    access: Access::ThisComputerKeyOrCookie,
    handler: shutdown,
    doc: Operation {
        id: "shut_down_gateway",
        description: "Stops the Gateway: it answers 202 at once, then stops every model server it started and exits. \
            Every model is unloaded and every chat and download in progress is cut off. \
            Only a program on this computer may call it. \
            To free one model's memory without stopping the Gateway, use unload_model instead.",
        tag: Tag::Running,
        marks: Marks::DESTRUCTIVE,
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 202,
            description: "The stop has begun.",
            content: Content::Empty,
        }],
    },
};

/// `POST /shutdown`: 202 with an empty body (PLAN.md, the conductor's
/// sprint-1 choice), then the stop sequence (C-3.7, S-1.24, S-1.26).
fn shutdown(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        tracing::info!("POST /shutdown asked the Gateway to stop");
        gate.stop.request();
        bare(StatusCode::ACCEPTED)
    })
}
