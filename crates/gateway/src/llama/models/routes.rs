//! The route the local models sign up: `GET /v1/models`.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use super::list::List;
use crate::http::Gate;
use crate::http::error::json;
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route};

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
            max_output and default_temperature appear only when the model's settings set them. \
            It changes nothing and starts no model. \
            A model still loading is not listed: to follow a load, use get_status or get_load_progress instead.",
        tag: Tag::ModelList,
        marks: Marks::READ,
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The models that can answer now.",
            content: Content::Json {
                schema: schema::<List<'static>>,
                example: include_str!("examples/list_models.json"),
            },
        }],
    },
};

/// `GET /v1/models`: the models that can answer now (C-5.1, S-9.1).
fn models(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let online = gate.chat.providers.get();
        json(StatusCode::OK, gate.models.list_with(&online.models))
    })
}
