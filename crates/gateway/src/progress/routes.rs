//! The routes the progress area signs up: `GET /admin/status` (C-7.2) and
//! the event stream `GET /admin/progress` (C-7.4). `/admin/status` has the
//! contract's minimum and the fields of S-10.24, with `?model=` for one
//! local model's entry (S-10.25); its body is built in [`super::status`].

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

use super::HEARTBEAT;
use super::status::{Status, build, entry};
use crate::auth::query_value;
use crate::chat::online::not_local;
use crate::http::Gate;
use crate::http::error::json;
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, schema};
use crate::http::registry::{Access, Credential, ROUTES, Route, Scope};
use crate::llama::models::ModelKind;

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
        description: "Reports the running profile, what the Gateway is busy with now, the models that can answer, the models still loading, which model routes can answer, live transcription's state, the Gateway's version, the running profile's model list, how many model servers run, the loading limits in effect, and an entry for each local model (its state, error, requests in progress, idle seconds, restarts, load bytes and context). \
            With `model`, it answers that local model's entry alone, whatever its state (404 model_not_found; 400 model_not_local for an online model). \
            It changes nothing. \
            To be told of each change as it happens rather than asking again, use stream_progress instead.",
        tag: Tag::Status,
        marks: Marks::READ,
        path: &[],
        query: &[Parameter {
            name: "model",
            description: "A local model's name, as list_library gives it: the answer is that model's entry alone.",
            required: false,
            schema: schema::<String>,
            example: "Qwen/Qwen3-8B-GGUF:Q4_K_M",
        }],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The Gateway's status now; with `model`, that local model's entry.",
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

/// `GET /admin/status`: the running profile, the progress summary and the
/// rest of S-10.24 (C-7.2); with `?model=`, that local model's entry alone.
fn status(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let paths = parts.extensions.get::<Credential>() == Some(&Credential::Cookie);
    let given = query_value(parts.uri.query().unwrap_or_default(), "model");
    Box::pin(async move {
        let body = match given {
            None => serde_json::to_vec(&build(&gate, paths)),
            Some(model) => {
                if gate.chat.providers.has(&model) {
                    return not_local(&model, true).into_response();
                }
                match gate.loads.known(&model).await {
                    Ok(name) => serde_json::to_vec(&entry(&gate, &name, paths)),
                    Err(error) => return error.into_response(),
                }
            }
        };
        json(StatusCode::OK, body.unwrap_or_default())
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

/// The model routes' rows: path, name and the kind of model they need.
const MODEL_ROUTES: [(&str, &str, &str); 3] = [
    ("/v1/chat/completions", "Chat completions", "chat"),
    ("/v1/embeddings", "Embeddings", "embedding"),
    ("/v1/rerank", "Rerank", "classifier"),
];

/// One row of `endpoints`.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "EndpointRow")]
pub(crate) struct Row {
    /// The route.
    path: &'static str,
    /// Its name.
    name: &'static str,
    /// Whether it can answer now.
    ready: bool,
    /// Whether a model it needs is downloading or loading.
    provisioning: bool,
}

/// `endpoints` (S-10.24, S-23.6), with `listed` the kinds of the models
/// `GET /v1/models` lists now. A model route's row is `ready` while it
/// lists a model of its kind, and `provisioning` while a local model of
/// that kind is downloading or loading; a loading model's kind is its
/// entry's `kind` key, else `chat` (S-9.16's rules read the file only when
/// it loads). The live-transcription row follows the speech load (S-23.6).
pub(super) fn endpoints(gate: &Gate, listed: &[String]) -> Vec<Row> {
    let entries = gate.library.local_models();
    let loading: Vec<&str> = gate
        .models
        .loading_names()
        .iter()
        .map(|name| {
            let entry = entries.iter().find(|entry| entry.name == *name);
            ModelKind::of(entry.and_then(|entry| entry.kind.as_deref())).name()
        })
        .collect();
    let mut rows: Vec<Row> = MODEL_ROUTES
        .iter()
        .map(|&(path, name, kind)| Row {
            path,
            name,
            ready: listed.iter().any(|listed| listed == kind),
            provisioning: loading.contains(&kind),
        })
        .collect();
    rows.push(Row {
        path: "/v1/realtime",
        name: "Live transcription",
        ready: gate.speech.ready(),
        provisioning: gate.speech.loading(),
    });
    rows
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
