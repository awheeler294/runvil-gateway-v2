//! The routes a model's place signs up: `GET /admin/model-path?model=`
//! (S-19.30) and `POST /admin/reveal` (S-19.31), for this computer only
//! (C-10.4, S-3.4), with the key or the sign-in cookie (S-3.6), the cookie
//! only from the page itself. Paths are shown as they are to every caller
//! these routes admit (S-3.9).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Asked, Blocked};
use crate::auth::query_value;
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType, json as answer};
use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, Parameter, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::library::remove::erase::plain;
use crate::settings::protected::private_problem;

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static MODEL_PATH: Route = Route {
    method: "GET",
    pattern: "/admin/model-path",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: model_path,
    lists_problems: false,
    doc: Operation {
        id: "get_model_path",
        description: "Gives where a repo, or one version of it, sits on this computer: the repo's folder in the models folder, else its newest snapshot in the Hugging Face cache, or a version's first file. \
            It changes nothing. \
            A repo or version not on the computer gets 404 `model_not_found`. \
            To open the file manager there, use reveal_model instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        path: &[],
        query: &[Parameter {
            name: "model",
            description: "The repo, <org>/<repo>, or one version of it, <org>/<repo>:<label>.",
            required: true,
            schema: schema::<String>,
            example: "Qwen/Qwen3-8B-GGUF:Q4_K_M",
        }],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Where it sits.",
            content: Content::Json {
                schema: schema::<ModelPath>,
                example: include_str!("examples/get_model_path.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static REVEAL: Route = Route {
    method: "POST",
    pattern: "/admin/reveal",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Admin,
    handler: reveal,
    lists_problems: false,
    doc: Operation {
        id: "reveal_model",
        description: "Opens this computer's file manager at a local model's file, shown selected, or at its folder: by repo or version, or by the file a listed model outside the Hugging Face cache runs from. \
            It writes and deletes nothing. \
            A network or device path, and another app's private folder, are refused with 403 `not_revealable` before anything is looked at on the disk. \
            To only learn where a model sits, use get_model_path instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<RevealRequest>,
            example: include_str!("examples/reveal_model-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The file manager was started there.",
            content: Content::Json {
                schema: schema::<Revealed>,
                example: include_str!("examples/reveal_model.json"),
            },
        }],
    },
};

/// `GET /admin/model-path`'s answer (S-19.30).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "ModelPath")]
pub(super) struct ModelPath {
    /// The place, as found.
    path: String,
    /// Whether it is a folder.
    folder: bool,
}

/// `POST /admin/reveal`'s body (S-19.31), for the OpenAPI document only:
/// the route reads the body itself, so its refusals keep the spec's words.
#[derive(Deserialize, JsonSchema)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
#[schemars(description = "What to show in the file manager (S-19.31).")]
pub(super) struct RevealRequest {
    /// By file: the file a listed model runs from.
    pub(super) path: Option<String>,
    /// By repo, `<org>/<repo>` or `<org>/<repo>:<label>`; by file, the
    /// model's name, to tell apart models sharing the file.
    pub(super) model: Option<String>,
}

/// `POST /admin/reveal`'s answer (S-19.31).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Revealed")]
pub(super) struct Revealed {
    /// The place opened.
    path: String,
}

/// S-19.31's 400 for a body with neither form.
fn required() -> ApiError {
    ApiError::malformed("path or model is required")
}

/// A 403 `not_revealable` with `message`.
fn not_revealable(message: String) -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        ErrorType::Authentication,
        "not_revealable",
        message,
    )
}

/// `blocked`'s answer; `not_found` is the 404's code and message.
pub(super) fn refused(blocked: Blocked, not_found: (&'static str, &str)) -> ApiError {
    let missing = |message: String| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            ErrorType::InvalidRequest,
            not_found.0,
            message,
        )
    };
    match blocked {
        Blocked::NoPathOrModel => required(),
        Blocked::BadRepo(repo) => ApiError::malformed(format!("Invalid repo: '{repo}'")),
        Blocked::BadVersion(label) => ApiError::malformed(format!("Invalid version: '{label}'")),
        Blocked::NoVersion(repo, label) if not_found.0 == "model_not_found" => missing(format!(
            "Version {label} not found on the computer for {repo}"
        )),
        Blocked::NoRepo | Blocked::NotFound | Blocked::NoVersion(..) => {
            missing(not_found.1.to_owned())
        }
        Blocked::Network => not_revealable(
            "A network or device path can't be opened: only files on this computer's drives may be (Windows would contact the computer it names).".to_owned(),
        ),
        Blocked::Private(path) => not_revealable(private_problem("path", &plain(&path))),
        Blocked::Several => ApiError::malformed("Several models share this path; pass its model"),
        Blocked::CannotOpen(reason) => {
            tracing::warn!("cannot open the file manager: {reason}");
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorType::Server,
                "reveal_error",
                "Failed to open file manager",
            )
        }
        Blocked::Task(reason) => {
            let message = format!("reading the disk failed: {reason}");
            tracing::error!("{message}");
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorType::Server,
                "blocking_task_failed",
                message,
            )
        }
    }
}

/// `GET /admin/model-path?model=` (S-19.30).
fn model_path(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let model = query_value(parts.uri.query().unwrap_or_default(), "model").unwrap_or_default();
    Box::pin(async move {
        match Arc::clone(&gate.library).model_path(model).await {
            Ok(place) => answer(
                StatusCode::OK,
                serde_json::to_vec(&ModelPath {
                    path: plain(&place.path),
                    folder: place.folder,
                })
                .unwrap_or_default(),
            ),
            Err(blocked) => refused(
                blocked,
                ("model_not_found", "Model not found on the computer"),
            )
            .into_response(),
        }
    })
}

/// What a reveal body asks (S-19.31): by file when it has a text `path`,
/// else by repo when it has a text `model`.
pub(super) fn asked(bytes: &[u8]) -> Result<Asked, ApiError> {
    let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(bytes) else {
        return Err(required());
    };
    let text = |name: &str| match object.get(name) {
        Some(Value::String(text)) => Some(text.clone()),
        _ => None,
    };
    match (text("path"), text("model")) {
        (Some(path), model) => Ok(Asked::File(path, model)),
        (None, Some(model)) => Ok(Asked::Repo(model)),
        (None, None) => Err(required()),
    }
}

/// `POST /admin/reveal` (S-19.31).
fn reveal(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let revealed = async {
            let (parts, body) = request.into_parts();
            let bytes = read_json(&parts, body).await?;
            let asked = asked(&bytes)?;
            Arc::clone(&gate.library)
                .reveal(asked)
                .await
                .map_err(|blocked| {
                    refused(
                        blocked,
                        ("reveal_path_not_found", "Model not found on the computer"),
                    )
                })
        };
        match revealed.await {
            Ok(path) => answer(
                StatusCode::OK,
                serde_json::to_vec(&Revealed { path: plain(&path) }).unwrap_or_default(),
            ),
            Err(error) => error.into_response(),
        }
    })
}
