//! The routes the local models sign up: `GET /v1/models`, and the same
//! list with a trailing `/` (S-9.1).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use super::list::List;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route};

/// The list's answer when it works.
const LISTED: &[Answer] = &[Answer {
    status: 200,
    description: "The models that can answer now.",
    content: Content::Json {
        schema: schema::<List<'static>>,
        example: include_str!("examples/list_models.json"),
    },
}];

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static MODELS: Route = Route {
    method: "GET",
    pattern: "/v1/models",
    access: Access::KeyOrLoopbackTrust,
    handler: models,
    lists_problems: false,
    doc: Operation {
        id: "list_models",
        description: "Lists the models that can answer now, local models first, then online models, in the OpenAI list shape, with each model's kind, description, context size, thinking support and capabilities. \
            A model loaded from a file found on disk is listed by its short public name, never its path; quant and native_context appear when its file names them, and max_output and default_temperature only when the model's settings set them. \
            It changes nothing, starts no model and reads no file. \
            A model still loading is not listed: to follow a load, use get_status or get_load_progress instead.",
        tag: Tag::ModelList,
        marks: Marks::READ,
        query: &[],
        headers: &[],
        body: None,
        answers: LISTED,
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static MODELS_SLASH: Route = Route {
    method: "GET",
    pattern: "/v1/models/",
    access: Access::KeyOrLoopbackTrust,
    handler: models,
    lists_problems: false,
    doc: Operation {
        id: "list_models_with_slash",
        description: "The same list as list_models, for callers that add a trailing slash. \
            It changes nothing and starts no model. \
            Prefer list_models.",
        tag: Tag::ModelList,
        marks: Marks::READ,
        query: &[],
        headers: &[],
        body: None,
        answers: LISTED,
    },
};

/// `GET /v1/models`: the models that can answer now (C-5.1, S-9.1), in the
/// library's order, read without the disk.
fn models(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let online = gate.chat.providers.get();
        let order = gate.library.order();
        let aliases = gate.library.aliases();
        answer(gate.models.list_with(&online.models, &order, &aliases))
    })
}

/// The list `built`, or 500 `blocking_task_failed` saying why it could not
/// be built, never an empty body in its place (S-9.1, decision 507).
pub(super) fn answer(built: Result<Vec<u8>, String>) -> Response {
    match built {
        Ok(body) => json(StatusCode::OK, body),
        Err(reason) => {
            let message = format!("listing models failed: {reason}");
            tracing::error!("{message}");
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorType::Server,
                "blocking_task_failed",
                message,
            )
            .into_response()
        }
    }
}
