//! The monitor routes (S-21.21 to S-21.23): `GET /admin/requests`,
//! `GET /admin/requests/{id}` and `DELETE /admin/requests`, for this
//! computer and the Settings page's sign-in cookie only, never the key
//! alone (S-21.2). Reading runs off the request threads within 10 seconds
//! (past it, 500 `blocking_task_failed`, as the log routes); keys are
//! hidden by value in all they show (decision 579).

use std::sync::Arc;
use std::time::Duration;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;

use super::Monitor;
use super::row::{Entry, Full, now_seconds};
use crate::auth::query_value;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, Parameter, Tag, piece, schema,
};
use crate::http::registry::{Access, Params, ROUTES, Route, Scope};
use crate::log::mask::hide_values;

/// How long reading the monitor may take.
const READ_LIMIT: Duration = Duration::from_secs(10);

/// The slots, running requests, waiting requests and free slots of the
/// loaded local models (S-21.21, decision 574).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct Queue {
    /// Their request slots.
    pub(crate) capacity: u32,
    /// Their running requests.
    pub(crate) active: u32,
    /// Their waiting requests (none until waiting lines exist, S-8.12).
    pub(crate) queued: u32,
    /// Their free slots.
    pub(crate) free: u32,
}

/// `GET /admin/requests`'s answer (S-21.21).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub(crate) struct Listed {
    /// `generating` while any row runs, else `ready` with a local model
    /// loaded, else `idle`.
    pub(crate) status: String,
    /// Now, in seconds since 1970.
    pub(crate) server_time: f64,
    /// The first loaded local model, or null.
    pub(crate) active_model: Option<String>,
    /// Its context, or null.
    pub(crate) context_length: Option<u32>,
    /// How many rows are running.
    pub(crate) active_requests: u32,
    /// The loaded local models' slots, or null when none is loaded.
    pub(crate) queue: Option<Queue>,
    /// `[server] request_monitor`.
    pub(crate) enabled: bool,
    /// The rows, newest first, without their full prompt and reply.
    pub(crate) entries: Vec<Entry>,
}

/// `DELETE /admin/requests`'s answer (S-21.23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct Cleared {
    /// Always true.
    pub(crate) cleared: bool,
}

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static LIST: Route = Route {
    method: "GET",
    pattern: "/admin/requests",
    access: Access::ThisComputerCookieOnly,
    scope: Scope::Admin,
    handler: list,
    lists_problems: false,
    doc: Operation {
        id: "list_requests",
        description: concat!(
            "Lists the recent chats the Gateway recorded, newest first, with the start of each prompt and reply, tokens and speed, and what the local models are doing now. \
            It only reads; keys are shown as `<redacted>`. Recent chats are kept in memory only. ",
            "Only the Settings page, opened in a browser from the tray, may call it: the key alone is refused.",
            " To see one chat whole, use read_request; to empty the list, use clear_requests."
        ),
        tag: Tag::Logs,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "What the local models are doing and the recorded chats.",
            content: Content::Json {
                schema: schema::<Listed>,
                example: include_str!("examples/list_requests.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static ONE: Route = Route {
    method: "GET",
    pattern: "/admin/requests/{id}",
    access: Access::ThisComputerCookieOnly,
    scope: Scope::Admin,
    handler: one,
    lists_problems: false,
    doc: Operation {
        id: "read_request",
        description: concat!(
            "Gives one recorded chat whole: its prompt as text, the reply as gathered (at most 12,000 characters), tokens and speed. \
            It only reads; keys are shown as `<redacted>`. ",
            "Only the Settings page, opened in a browser from the tray, may call it: the key alone is refused.",
            " To list the chats, use list_requests."
        ),
        tag: Tag::Logs,
        marks: Marks::READ,
        path: &[piece(
            "id",
            "The chat's id, as list_requests or a reply's X-Runvil-Monitor-Id header gives it.",
            "mon-0123456789abcdef0123456789abcdef",
        )],
        query: &[Parameter {
            name: "include_prompt",
            description: "`false` to leave the prompt out; `true` when left out.",
            required: false,
            schema: schema::<String>,
            example: "false",
        }],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The chat, with its prompt and reply.",
            content: Content::Json {
                schema: schema::<Full>,
                example: include_str!("examples/read_request.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static CLEAR: Route = Route {
    method: "DELETE",
    pattern: "/admin/requests",
    access: Access::ThisComputerCookieOnly,
    scope: Scope::Admin,
    handler: clear,
    lists_problems: false,
    doc: Operation {
        id: "clear_requests",
        description: concat!(
            "Empties the list of recorded chats: every finished chat is dropped and cannot be read again; chats still running stay and are recorded to their end. ",
            "Only the Settings page, opened in a browser from the tray, may call it: the key alone is refused.",
            " To look at the list first, use list_requests."
        ),
        tag: Tag::Logs,
        marks: Marks::DESTRUCTIVE,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The finished chats were dropped.",
            content: Content::Json {
                schema: schema::<Cleared>,
                example: "{\"cleared\": true}",
            },
        }],
    },
};

/// Runs `work` off the request threads within [`READ_LIMIT`]; `None`
/// past it or when it failed.
async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let job = tokio::task::spawn_blocking(work);
    tokio::time::timeout(READ_LIMIT, job).await.ok()?.ok()
}

/// `value` as JSON with status 200.
fn ok_json(value: &impl Serialize) -> Response {
    json(
        StatusCode::OK,
        serde_json::to_vec(value).unwrap_or_default(),
    )
}

/// The 500 for a read that failed or took too long.
fn too_long() -> Response {
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "blocking_task_failed",
        "Reading the request monitor failed or took too long.",
    )
    .into_response()
}

/// `GET /admin/requests` (S-21.21).
fn list(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let serving = gate.models.serving();
        let monitor = Arc::clone(&gate.monitor);
        match off_thread(move || listed(&monitor, &serving)).await {
            Some(listed) => ok_json(&listed),
            None => too_long(),
        }
    })
}

/// The monitor's list, with `serving` the ready local models, each with
/// its context and slots.
fn listed(monitor: &Monitor, serving: &[(String, Option<u32>, u32)]) -> Listed {
    let rows = monitor.entries();
    let count = |rows: &mut dyn Iterator<Item = &(Entry, Option<String>)>| {
        u32::try_from(rows.count()).unwrap_or(u32::MAX)
    };
    let running = || {
        rows.iter()
            .filter(|(entry, _)| entry.status == super::row::Status::Running)
    };
    let active_requests = count(&mut running());
    let queue = (!serving.is_empty()).then(|| {
        let capacity = serving.iter().map(|(_, _, slots)| *slots).sum::<u32>();
        let active = count(&mut running().filter(|(_, local)| {
            local
                .as_ref()
                .is_some_and(|local| serving.iter().any(|(name, _, _)| name == local))
        }));
        Queue {
            capacity,
            active,
            queued: 0,
            free: capacity.saturating_sub(active),
        }
    });
    let status = if active_requests > 0 {
        "generating"
    } else if serving.is_empty() {
        "idle"
    } else {
        "ready"
    };
    let first = serving.first();
    Listed {
        status: status.to_owned(),
        server_time: now_seconds(),
        active_model: first.map(|(name, _, _)| name.clone()),
        context_length: first.and_then(|(_, context, _)| *context),
        active_requests,
        queue,
        enabled: monitor.enabled(),
        entries: rows.into_iter().map(|(entry, _)| entry).collect(),
    }
}

/// `GET /admin/requests/{id}` (S-21.22).
#[expect(
    clippy::needless_pass_by_value,
    reason = "the registry's handlers take the request by value"
)]
fn one(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let id = request
        .extensions()
        .get::<Params>()
        .and_then(|params| params.get("id"))
        .unwrap_or_default()
        .to_owned();
    let query = request.uri().query().unwrap_or_default().to_owned();
    Box::pin(async move {
        let include_prompt = match query_value(&query, "include_prompt").as_deref() {
            None | Some("true") => true,
            Some("false") => false,
            Some(_) => {
                return ApiError::malformed("include_prompt must be true or false.")
                    .with_param("include_prompt")
                    .into_response();
            }
        };
        let monitor = Arc::clone(&gate.monitor);
        let found = off_thread(move || {
            let (entry, reply, prompt) = monitor.one(&id)?;
            let secrets = monitor.secrets.values();
            let prompt = prompt
                .filter(|_| include_prompt)
                .map(|prompt| hide_values(&prompt, &secrets));
            Some(Full {
                entry,
                reply,
                prompt,
            })
        })
        .await;
        match found {
            Some(Some(full)) => ok_json(&full),
            Some(None) => ApiError::new(
                StatusCode::NOT_FOUND,
                ErrorType::InvalidRequest,
                "request_not_found",
                "Monitor entry not found",
            )
            .into_response(),
            None => too_long(),
        }
    })
}

/// `DELETE /admin/requests` (S-21.23).
#[expect(
    clippy::needless_pass_by_value,
    reason = "the registry's handlers take the gate by value"
)]
fn clear(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    gate.monitor.clear();
    Box::pin(async move { ok_json(&Cleared { cleared: true }) })
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
