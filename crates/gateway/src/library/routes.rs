//! The routes the library area signs up: `GET /admin/library` (S-9.7),
//! `GET /admin/model-info?model=` (S-9.17) and `GET /admin/orphans`
//! (S-19.27), for this computer only (C-10.4, S-3.4), with the key or the
//! sign-in cookie (S-3.6); model details for a Hugging Face repo that is no
//! local model ask Hugging Face ([`super::repo`], S-9.18); and
//! `GET /admin/model-chat-template?model=` (S-9.19), for any computer with
//! either. Only the sign-in cookie sees paths (S-3.9).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::{Details, Row};
use crate::auth::query_value;
use crate::hf::TOKEN_PARAMETER;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, schema};
use crate::http::registry::{Access, Credential, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static LIBRARY: Route = Route {
    method: "GET",
    pattern: "/admin/library",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: library,
    lists_problems: false,
    doc: Operation {
        id: "list_library",
        description: "Lists every model on this computer that the Gateway knows, read from the disk now: models named in the settings, downloads, GGUF files put into the models folder by hand (named by their path; removable like downloads), the models in the Hugging Face cache and in the default cache when another is set, and the models of LM Studio, Ollama (named ollama/<repo>:<tag>) and Hermes (named by their path), and the models in scan folders ([local] scan_dirs and --scan-dir, named by their path), these last only read and never removed, and whether each is loaded. Helper models other features download are left out. \
            It changes nothing. \
            File names and folders are shown only to the Settings page signed in with its cookie. \
            For one model's details, use get_model_info; for the models that can answer now, use list_models instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Every local model.",
            content: Content::Json {
                schema: schema::<Listed>,
                example: include_str!("examples/list_library.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static MODEL_INFO: Route = Route {
    method: "GET",
    pattern: "/admin/model-info",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: model_info,
    lists_problems: false,
    doc: Operation {
        id: "get_model_info",
        description: "Gives one local model's details: what it can do, its quantization, its native context, its size and the settings it would load with now. \
            For a Hugging Face repo that is not on this computer (owner/repo or owner/repo:QUANT), it asks Hugging Face, without downloading anything, whether the repo has GGUF files, a vision part and an embedding model; what Hugging Face cannot answer reads as false, and the local fields are null. \
            It changes nothing on this computer. \
            Any other name the Gateway does not know gets 404 `model_not_found`. \
            To list every local model, use list_library instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        path: &[],
        query: &[Parameter {
            name: "model",
            description: "The model's name, as list_library gives it, or a Hugging Face repo.",
            required: true,
            schema: schema::<String>,
            example: "Qwen/Qwen3-8B-GGUF:Q4_K_M",
        }],
        headers: &[TOKEN_PARAMETER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The model's details.",
            content: Content::Json {
                schema: schema::<Details>,
                example: include_str!("examples/get_model_info.json"),
            },
        }],
    },
};

/// `GET /admin/library`'s body.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "LibraryList")]
pub(crate) struct Listed {
    models: Vec<Row>,
}

/// `GET /admin/library`: every local model (S-9.7), read from the disk now.
fn library(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let paths = parts.extensions.get::<Credential>() == Some(&Credential::Cookie);
    Box::pin(async move {
        match Arc::clone(&gate.library).rows(paths).await {
            Ok(models) => json(
                StatusCode::OK,
                serde_json::to_vec(&Listed { models }).unwrap_or_default(),
            ),
            Err(reason) => failed(&format!("listing models failed: {reason}")),
        }
    })
}

/// `GET /admin/model-info?model=`: one local model's details (S-9.17), or
/// what Hugging Face says about a repo that is no local model (S-9.18).
fn model_info(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let credential = parts.extensions.get::<Credential>().copied();
    let given = query_value(parts.uri.query().unwrap_or_default(), "model")
        .filter(|model| !model.is_empty());
    Box::pin(async move {
        let Some(given) = given else {
            return ApiError::malformed("`model` is required").into_response();
        };
        // An online model, by its name or an alias of it (S-9.10, S-9.11).
        let alias = gate.library.alias_model(&given);
        let online = |name: &str| gate.chat.providers.has(name);
        if online(&given) || alias.as_deref().is_some_and(online) {
            return crate::chat::online::not_local(&given, false).into_response();
        }
        // An alias whose model matches nothing names that model (S-9.10);
        // it is never asked of Hugging Face (decision 4 of 16.37).
        let repo = alias
            .is_none()
            .then(|| super::repo::shape(&given))
            .flatten();
        let missing = alias.map_or_else(|| given.clone(), |model| super::hide::public_name(&model));
        match Arc::clone(&gate.library).details(given.clone()).await {
            Ok(Some(details)) => json(
                StatusCode::OK,
                serde_json::to_vec(&details).unwrap_or_default(),
            ),
            Err(reason) => failed(&format!("reading the model's details failed: {reason}")),
            // Only once no local model matched (S-9.18).
            Ok(None) if let Some(repo) = repo => {
                // S-17.5's token; a bad header is 400 before anything is
                // sent (decision 2 of 16.37).
                let token = match gate.hf.token(&parts.headers, credential.as_ref()) {
                    Ok(token) => token,
                    Err(error) => return error.into_response(),
                };
                let facts = gate
                    .hf
                    .ask_about(token.as_deref(), &repo.org, &repo.repo)
                    .await;
                let details = Details::of_repo(given, repo.quant, facts);
                json(
                    StatusCode::OK,
                    serde_json::to_vec(&details).unwrap_or_default(),
                )
            }
            Ok(None) => ApiError::new(
                StatusCode::NOT_FOUND,
                ErrorType::InvalidRequest,
                "model_not_found",
                format!("The model `{missing}` does not exist."),
            )
            .into_response(),
        }
    })
}

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static MODEL_CHAT_TEMPLATE: Route = Route {
    method: "GET",
    pattern: "/admin/model-chat-template",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: model_chat_template,
    lists_problems: false,
    doc: Operation {
        id: "get_model_chat_template",
        description: "Gives the chat template stored in a local model's file, read without loading it: the same template its model server reports once loaded. \
            It is null when the file is not on this computer, holds no template, the template is over 512 KiB, or the name is no local model. \
            It changes nothing. \
            For the model's other details, use get_model_info instead.",
        tag: Tag::ModelList,
        marks: Marks::READ,
        path: &[],
        query: &[Parameter {
            name: "model",
            description: "The model's name, alias or the public name list_models shows.",
            required: true,
            schema: schema::<String>,
            example: "Qwen/Qwen3-8B-GGUF:Q4_K_M",
        }],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The model's built-in chat template, or null.",
            content: Content::Json {
                schema: schema::<ChatTemplate>,
                example: include_str!("examples/get_model_chat_template.json"),
            },
        }],
    },
};

/// `GET /admin/model-chat-template`'s answer (S-9.19).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "ModelChatTemplate")]
pub(crate) struct ChatTemplate {
    /// The name as given.
    model: String,
    /// The template stored in the model's file, or `null`.
    chat_template: Option<String>,
}

/// `GET /admin/model-chat-template?model=`: a local model's built-in chat
/// template (S-9.19), from any computer with the key or the cookie (S-3.4).
fn model_chat_template(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let given = query_value(parts.uri.query().unwrap_or_default(), "model")
        .filter(|model| !model.is_empty());
    Box::pin(async move {
        let Some(given) = given else {
            return ApiError::malformed("`model` is required").into_response();
        };
        // An online model, by its name or an alias of it (S-9.10, S-9.11).
        let alias = gate.library.alias_model(&given);
        let online = |name: &str| gate.chat.providers.has(name);
        if online(&given) || alias.as_deref().is_some_and(online) {
            return crate::chat::online::not_local(&given, false).into_response();
        }
        match Arc::clone(&gate.library).chat_template(&given).await {
            Ok(chat_template) => json(
                StatusCode::OK,
                serde_json::to_vec(&ChatTemplate {
                    model: given,
                    chat_template,
                })
                .unwrap_or_default(),
            ),
            Err(reason) => failed(&format!(
                "reading the model's chat template failed: {reason}"
            )),
        }
    })
}

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static ORPHANS: Route = Route {
    method: "GET",
    pattern: "/admin/orphans",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: orphans,
    lists_problems: false,
    doc: Operation {
        id: "list_orphans",
        description: "Lists the unused companion files (shared parts of image and video models) a free-up-space screen would offer. \
            The Gateway lists no such models, so the list is always empty. \
            It changes nothing. \
            To free space taken by a local model, use remove_model_files instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The unused companion files: none.",
            content: Content::Json {
                schema: schema::<Orphans>,
                example: include_str!("examples/list_orphans.json"),
            },
        }],
    },
};

/// `GET /admin/orphans`'s answer (S-19.27).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Orphans")]
pub(crate) struct Orphans {
    /// The unused companion files: always empty.
    orphans: Vec<Map<String, Value>>,
    /// The bytes they take: always 0.
    total_bytes: u64,
}

/// `GET /admin/orphans` (S-19.27, C-8.5): companion files are the shared
/// parts of image and video models, which the Gateway does not list, so
/// the list is always empty and nothing is ever removed.
fn orphans(_gate: Arc<Gate>, _request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let body = Orphans {
            orphans: Vec::new(),
            total_bytes: 0,
        };
        json(
            StatusCode::OK,
            serde_json::to_vec(&body).unwrap_or_default(),
        )
    })
}

/// 500 `blocking_task_failed` with `message`: the disk work failed (C-11.2;
/// never an empty answer in its place).
fn failed(message: &str) -> Response {
    tracing::error!("{message}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "blocking_task_failed",
        message,
    )
    .into_response()
}
