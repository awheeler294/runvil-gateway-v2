//! The embedding helper's routes (S-15.40 to S-15.42): `GET
//! /admin/embedding-model`, `GET /admin/embedding-model/resolve?model=` and
//! `POST /admin/embedding-model/unload`, for any computer with the key or
//! the sign-in cookie (S-3.4, S-3.6).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;

use crate::auth::query_value;
use crate::http::Gate;
use crate::http::error::{ApiError, json as answer};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route, Scope};

/// S-15.40's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "EmbeddingModelState")]
pub(crate) struct EmbeddingState {
    /// The embedding model in effect.
    pub(crate) embedding_model: String,
    /// Its GGUF repo.
    pub(crate) gguf_repo: String,
    /// The built-in default.
    pub(crate) default_model: String,
    /// The built-in default's GGUF repo.
    pub(crate) default_gguf_repo: String,
    /// Whether `[local] embedding_model` names another model.
    pub(crate) custom: bool,
    /// Whether the model that answers for it is running and ready.
    pub(crate) loaded: bool,
    /// Whether that model or the helper the Gateway added is running.
    pub(crate) helper_loaded: bool,
    /// `auto`, `cpu` or `gpu`.
    pub(crate) device: &'static str,
}

/// S-15.41's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "EmbeddingModelChoice")]
pub(crate) struct Resolved {
    /// The name as given.
    pub(crate) model: String,
    /// The GGUF repo.
    pub(crate) repo: Option<String>,
    /// The files' paths in the repo.
    pub(crate) files: Option<Vec<String>>,
    /// Whether all are on the computer already.
    pub(crate) on_disk: bool,
    /// Their total size; `null` when all are on disk.
    pub(crate) size_bytes: Option<u64>,
    /// Why the files cannot be planned.
    pub(crate) error: Option<String>,
}

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static STATE: Route = Route {
    method: "GET",
    pattern: "/admin/embedding-model",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: state,
    lists_problems: false,
    doc: Operation {
        id: "get_embedding_model",
        description: "Tells which model answers embeddings by default and whether it runs: the embedding model in effect and its GGUF repo, the built-in default, whether `[local] embedding_model` names another model, whether the model that answers for it is running and ready, whether it or the helper the Gateway added is running, and the device setting. \
            To change them, edit `[local] embedding_model` and `[local] embedding_device` in the settings. \
            This call changes nothing.",
        tag: Tag::Loading,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The embedding model's state.",
            content: Content::Json {
                schema: schema::<EmbeddingState>,
                example: include_str!("examples/get_embedding_model.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static RESOLVE: Route = Route {
    method: "GET",
    pattern: "/admin/embedding-model/resolve",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: resolve,
    lists_problems: false,
    doc: Operation {
        id: "resolve_embedding_model",
        description: "Tells, without downloading anything, what choosing a model as the embedding model would download: the GGUF repo, the files, whether they are on the computer and their size. \
            When the files cannot be planned (no such repo, no file for the quant, no network), `error` says why. \
            It changes nothing.",
        tag: Tag::Loading,
        marks: Marks::READ,
        path: &[],
        query: &[Parameter {
            name: "model",
            description: "The model, `org/repo` or `org/repo:QUANT`.",
            required: true,
            schema: schema::<String>,
            example: "unsloth/bge-small-en-v1.5",
        }],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "What the choice would download, or why it cannot be planned.",
            content: Content::Json {
                schema: schema::<Resolved>,
                example: include_str!("examples/resolve_embedding_model.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static UNLOAD: Route = Route {
    method: "POST",
    pattern: "/admin/embedding-model/unload",
    access: Access::KeyOrCookie,
    scope: Scope::Admin,
    handler: unload,
    lists_problems: false,
    doc: Operation {
        id: "unload_embedding_helper",
        description: "Unloads the embedding helper the Gateway added, even mid-reply; the next request that needs it starts it again. \
            A configured model that answers for the setting is not touched (unload_model unloads it). \
            It changes no setting and deletes no file.",
        tag: Tag::Loading,
        marks: Marks::DESTRUCTIVE,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The embedding model's state after the unload.",
            content: Content::Json {
                schema: schema::<EmbeddingState>,
                example: include_str!("examples/get_embedding_model.json"),
            },
        }],
    },
};

/// `value` as a JSON answer with 200.
fn ok(value: &impl Serialize) -> Response {
    answer(
        StatusCode::OK,
        serde_json::to_vec(value).unwrap_or_default(),
    )
}

/// `GET /admin/embedding-model` (S-15.40).
fn state(gate: Arc<Gate>, _request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { ok(&gate.loads.embedding_state()) })
}

/// `POST /admin/embedding-model/unload` (S-15.42).
fn unload(gate: Arc<Gate>, _request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        match gate.loads.unload_helper().await {
            Ok(()) => ok(&gate.loads.embedding_state()),
            Err(error) => error.into_response(),
        }
    })
}

/// `GET /admin/embedding-model/resolve?model=` (S-15.41).
#[expect(
    clippy::needless_pass_by_value,
    reason = "the registry's handlers take the request by value"
)]
fn resolve(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let model = query_value(request.uri().query().unwrap_or_default(), "model");
    Box::pin(async move {
        let model = model.unwrap_or_default();
        if let Err(error) = shape(&model) {
            return error.into_response();
        }
        ok(&gate.loads.resolve(&model).await)
    })
}

/// The messages of S-15.39's step 1.
const LENGTH: &str = "local.embedding_model must be a Hugging Face repo id of 1 to 512 characters";
const SHAPE: &str = "local.embedding_model: the Gateway runs embedding models as GGUF files in the model server; give org/repo or org/repo:QUANT";

/// S-15.39's step 1 for `name`: 1 to 512 characters without control
/// characters once surrounding spaces are removed, and `org/repo` or
/// `org/repo:QUANT`.
fn shape(name: &str) -> Result<(), ApiError> {
    let name = name.trim();
    let length = name.chars().count();
    if !(1..=512).contains(&length) || name.chars().any(char::is_control) {
        return Err(ApiError::malformed(LENGTH));
    }
    let with_quant = if name.contains(':') {
        name.to_owned()
    } else {
        format!("{name}:F16")
    };
    crate::download::pick::parse_source(&with_quant)
        .map(|_| ())
        .map_err(|_| ApiError::malformed(SHAPE))
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
