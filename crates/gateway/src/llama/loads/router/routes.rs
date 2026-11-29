//! The routes llama-server's router loads and unloads with (S-4.13):
//! `POST /models/load` and `POST /models/unload`, for holders of the key or
//! the sign-in cookie (S-3.6), from other computers too (S-3.4).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use super::{Done, RouterLoadRequest};
use crate::hf::TOKEN_PARAMETER;
use crate::http::Gate;
use crate::http::error::{ApiError, json};
use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::llama::loads::body::UnloadRequest;

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static ROUTER_LOAD: Route = Route {
    method: "POST",
    pattern: "/models/load",
    access: Access::KeyOrCookie,
    scope: Scope::Admin,
    handler: router_load,
    lists_problems: false,
    doc: Operation {
        id: "router_load_model",
        description: "Loads a local model as llama-server's model router does for apps such as Open WebUI, and answers once it is ready with `success` and the model's public name. \
            It loads exactly as load_model does with only `model` given: other models may be unloaded to make room, its files are downloaded first if needed (with the token in the `X-Runvil-HF-Token` header, never kept), and this can take minutes; every other field is ignored. \
            To load with settings, use load_model instead; to follow the load, use get_load_progress.",
        tag: Tag::Serving,
        marks: Marks::AT_ONCE,
        path: &[],
        query: &[],
        headers: &[TOKEN_PARAMETER],
        body: Some(RequestBody {
            schema: schema::<RouterLoadRequest>,
            example: include_str!("examples/router_load_model-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The model is ready.",
            content: Content::Json {
                schema: schema::<Done>,
                example: include_str!("examples/router_load_model.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static ROUTER_UNLOAD: Route = Route {
    method: "POST",
    pattern: "/models/unload",
    access: Access::KeyOrCookie,
    scope: Scope::Admin,
    handler: router_unload,
    lists_problems: false,
    doc: Operation {
        id: "router_unload_model",
        description: "Unloads a local model, or cancels its load in progress, as llama-server's model router does, and answers with `success` and the model's public name. \
            It unloads exactly as unload_model does: without `force` it is refused while the model has a chat in progress; with `force` those chats are cut off; a model not loaded is unloaded at once. \
            Prefer unload_model, which also says whether a model server was stopped.",
        tag: Tag::Serving,
        marks: Marks::DESTRUCTIVE,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<UnloadRequest>,
            example: include_str!("examples/router_unload_model-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The model is unloaded.",
            content: Content::Json {
                schema: schema::<Done>,
                example: include_str!("examples/router_unload_model.json"),
            },
        }],
    },
};

/// `answered` as a JSON answer with 200, or its error.
fn answer(answered: Result<Done, ApiError>) -> Response {
    match answered {
        Ok(done) => json(
            StatusCode::OK,
            serde_json::to_vec(&done).unwrap_or_default(),
        ),
        Err(error) => error.into_response(),
    }
}

/// `POST /models/load` (S-4.13).
fn router_load(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { answer(super::load(gate, request).await) })
}

/// `POST /models/unload` (S-4.13).
fn router_unload(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { answer(super::unload(gate, request).await) })
}
