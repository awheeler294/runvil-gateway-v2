//! The command queue's cancel routes, `POST /admin/queue/cancel` and
//! `POST /admin/queue/cancel-pending` (S-18.36, C-8.5), for any admitted
//! peer with the key or the sign-in cookie (S-3.6). They cancel what the
//! queue ([`super`]) names, through the owner of that kind of
//! command: a download as `DELETE /admin/downloads/{id}` does (S-18.17),
//! an apply that has not begun writing as a revert does (S-2.9). The
//! speech load shows in the queue but cannot be cancelled, so a cancel
//! aimed at it answers `false` (SPEC-QUESTIONS.md row 89).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Found, Kind, Place};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, json};
use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static CANCEL: Route = Route {
    method: "POST",
    pattern: "/admin/queue/cancel",
    access: Access::KeyOrCookie,
    scope: Scope::Admin,
    handler: cancel,
    lists_problems: false,
    doc: Operation {
        id: "cancel_queue_active",
        description: "Cancels the running command that started last, the one `queue.active` in get_status names: a download as cancel_download does, or an apply that has not begun writing. \
            It takes no body. \
            It answers `cancelled` true when a command was cancelled, and false when there was none or it cannot be cancelled (a command past its last step, or the speech load). \
            To cancel one of the other commands, use cancel_queue_pending instead.",
        tag: Tag::Status,
        marks: Marks::DESTRUCTIVE,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Whether a command was cancelled.",
            content: Content::Json {
                schema: schema::<Cancelled>,
                example: include_str!("examples/cancel_queue.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static CANCEL_PENDING: Route = Route {
    method: "POST",
    pattern: "/admin/queue/cancel-pending",
    access: Access::KeyOrCookie,
    scope: Scope::Admin,
    handler: cancel_pending,
    lists_problems: false,
    doc: Operation {
        id: "cancel_queue_pending",
        description: "Cancels the command at place `index` (counting from 0) in `queue.pending` of get_status, as the list stands when this arrives: a job that ended since it was read moves the later ones up, so read the queue just before cancelling. \
            It answers `cancelled` true when a command was cancelled, and false when there was none at that place or it cannot be cancelled. \
            To cancel the active command, use cancel_queue_active instead.",
        tag: Tag::Status,
        marks: Marks::DESTRUCTIVE,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<PendingRequest>,
            example: include_str!("examples/cancel_queue_pending-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "Whether a command was cancelled.",
            content: Content::Json {
                schema: schema::<Cancelled>,
                example: include_str!("examples/cancel_queue_pending.json"),
            },
        }],
    },
};

/// The body of `POST /admin/queue/cancel-pending` (S-18.36), for the
/// OpenAPI document and [`index`].
#[derive(Deserialize, JsonSchema)]
#[schemars(description = "Which pending command to cancel (S-18.36).")]
struct PendingRequest {
    /// The place in `queue.pending`, counting from 0.
    index: u64,
}

/// The answer of both routes (S-18.36).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "QueueCancelled")]
struct Cancelled {
    /// True when a command was cancelled.
    cancelled: bool,
}

/// `index` in a `cancel-pending` body: a JSON object with a whole,
/// non-negative number.
fn index(bytes: &[u8]) -> Result<usize, ApiError> {
    let expected = || ApiError::malformed("expected {\"index\": <whole number>}");
    let body: PendingRequest = serde_json::from_slice(bytes).map_err(|_| expected())?;
    usize::try_from(body.index).map_err(|_| expected())
}

/// Cancels the command `found` names; whether one was cancelled.
async fn cancel_found(gate: &Gate, found: Option<Found>) -> bool {
    match found {
        Some(Found {
            kind: Kind::Download(id),
            ..
        }) => gate.downloads.cancel_running(id).await,
        // Exactly this apply, and only while it has not begun writing.
        Some(Found {
            kind: Kind::Apply,
            flag,
        }) => flag.cancel(),
        Some(Found {
            kind: Kind::SpeechLoad,
            ..
        })
        | None => false,
    }
}

/// The answer for `cancelled`.
fn answer(cancelled: bool) -> Response {
    json(
        StatusCode::OK,
        serde_json::to_vec(&Cancelled { cancelled }).unwrap_or_default(),
    )
}

/// `POST /admin/queue/cancel`: the active command.
fn cancel(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let found = gate.progress.queue().at(Place::Active);
        answer(cancel_found(&gate, found).await)
    })
}

/// `POST /admin/queue/cancel-pending`: `pending[index]`.
fn cancel_pending(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, body) = request.into_parts();
    Box::pin(async move {
        let place = match read_json(&parts, body).await {
            Ok(bytes) => index(&bytes),
            Err(error) => Err(error),
        };
        match place {
            Ok(place) => {
                let found = gate.progress.queue().at(Place::Pending(place));
                answer(cancel_found(&gate, found).await)
            }
            Err(error) => error.into_response(),
        }
    })
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
