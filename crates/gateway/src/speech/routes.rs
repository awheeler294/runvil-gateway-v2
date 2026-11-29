//! The route live transcription signs up: `GET /v1/realtime` (C-9.1,
//! S-23.1), with the key or the page's sign-in cookie (the owner's answer,
//! PLAN-32.md question 3); a request from another website is refused before
//! it runs (S-3.18). Before the upgrade it answers bare statuses with no
//! body: a query other than exactly `intent=transcription`, 400; otherwise,
//! while the live connection is not built, 503, as for speech not set up or
//! not ready yet.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use super::realtime::query;
use crate::http::Gate;
use crate::http::error::bare;
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static REALTIME: Route = Route {
    method: "GET",
    pattern: "/v1/realtime",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: realtime,
    lists_problems: false,
    doc: Operation {
        id: "open_live_transcription",
        description: "Opens Workshop's live transcription connection (a WebSocket, OpenAI's Realtime transcription events): the caller streams microphone audio and gets back the words. \
            The query must be exactly `intent=transcription`; anything else answers a bare 400. \
            While speech is not set up (the running profile names no speech model) or not loaded yet, it answers a bare 503. \
            Speech loads once per start, in the background.",
        tag: Tag::Search,
        marks: Marks::READ,
        path: &[],
        query: &[Parameter {
            name: "intent",
            description: "Always `transcription`, the only parameter.",
            required: true,
            schema: schema::<String>,
            example: "transcription",
        }],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 101,
            description: "The live connection, switched to the WebSocket protocol.",
            content: Content::Empty,
        }],
    },
};

/// `GET /v1/realtime`: the query's bare 400, else the bare 503 (S-23.1).
#[expect(
    clippy::needless_pass_by_value,
    reason = "the registry's handlers take the request by value"
)]
fn realtime(_: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let status = if query::accepted(request.uri().query()) {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::BAD_REQUEST
    };
    Box::pin(async move { bare(status) })
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
