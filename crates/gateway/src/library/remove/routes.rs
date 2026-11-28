//! The routes Remove from disk signs up: `POST /admin/library/remove`
//! (S-19.24) and `POST /admin/library/remove-preview` (S-19.28), for this
//! computer only (S-3.4), with the key or the sign-in cookie (S-3.6), the
//! cookie only from the page itself. Programs holding the key see no paths
//! (S-3.9, S-3.10) and a model named by its location as its code.
//!
//! A removal, in order: the body is read; the model is found and checked
//! (nothing on disk, not removable, a target outside the models folder);
//! a download or load of its repo refuses it; the model is unloaded, not
//! forced, and new loads wait; the repo is held against new downloads; the
//! files are deleted, the disk read afresh.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::erase::plain;
use super::{Failure, Refusal};
use crate::hf::names::repo_part;
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType, json as answer};
use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, Credential, ROUTES, Route, Scope};
use crate::library::hide::hide_paths;

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static REMOVE: Route = Route {
    method: "POST",
    pattern: "/admin/library/remove",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Admin,
    handler: remove,
    lists_problems: false,
    doc: Operation {
        id: "remove_model_files",
        description: "Deletes a local model's files from the disk and forgets the model; this cannot be undone. \
            A loaded model is unloaded first, and a download or load of its repo in progress makes it refuse. \
            Only versions the Gateway downloaded and GGUF files put into its models folder by hand (with their projector when no other model uses it) are removed; \
            models in the Hugging Face cache, other apps' folders, scan folders or named by their path in the settings are refused with 409 `not_removable`. \
            A model named by its location may be given as its location code. \
            To learn how much it would free first, use preview_model_removal; to only free its memory, use unload_model instead.",
        tag: Tag::OnComputer,
        marks: Marks::DESTRUCTIVE,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<RemoveRequest>,
            example: include_str!("examples/remove_model_files-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The model's files were deleted.",
            content: Content::Json {
                schema: schema::<Removed>,
                example: include_str!("examples/remove_model_files.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PREVIEW: Route = Route {
    method: "POST",
    pattern: "/admin/library/remove-preview",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: preview,
    lists_problems: false,
    doc: Operation {
        id: "preview_model_removal",
        description: "Says how many bytes removing a downloaded repo, or one version of it, would free on the disk. \
            It deletes nothing and changes nothing. \
            To delete the files, use remove_model_files instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<RemovePreviewRequest>,
            example: include_str!("examples/preview_model_removal-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "What removing it would free.",
            content: Content::Json {
                schema: schema::<Previewed>,
                example: include_str!("examples/preview_model_removal.json"),
            },
        }],
    },
};

/// `POST /admin/library/remove`'s body (S-19.24), for the OpenAPI document
/// only: the route reads the body itself, so its refusals keep the spec's
/// words.
#[derive(Deserialize, JsonSchema)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
#[schemars(description = "The model to remove (S-19.24).")]
pub(super) struct RemoveRequest {
    /// The model's name, as list_library gives it (a location code for a
    /// model named by its location, with the key).
    pub(super) model: String,
}

/// `POST /admin/library/remove`'s answer (S-19.24).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "RemovedModel")]
pub(super) struct Removed {
    /// The model removed, as the caller may see it.
    removed: String,
    /// The bytes freed on the disk.
    freed_bytes: u64,
}

/// `POST /admin/library/remove-preview`'s body (S-19.28), for the OpenAPI
/// document only, as [`RemoveRequest`].
#[derive(Deserialize, JsonSchema)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
#[schemars(description = "What to preview the removal of (S-19.28).")]
pub(super) struct RemovePreviewRequest {
    /// The repo: `name` or `owner/name`.
    pub(super) repo: String,
    /// One version of it; left out, null or blank, the whole repo.
    pub(super) version: Option<String>,
}

/// `POST /admin/library/remove-preview`'s answer (S-19.28).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "RemovalPreview")]
pub(super) struct Previewed {
    /// The repo, as sent.
    repo: String,
    /// The version, or null for the whole repo.
    version: Option<String>,
    /// The bytes removing it would free.
    freed_bytes: u64,
}

/// The request's body as a JSON object, and whether it came with the
/// sign-in cookie; `shape` is the body expected, for the 400's message.
async fn object(request: Request, shape: &str) -> Result<(Map<String, Value>, bool), ApiError> {
    let cookie = request.extensions().get::<Credential>() == Some(&Credential::Cookie);
    let expected = |detail: &str| ApiError::malformed(format!("expected {shape}: {detail}"));
    let (parts, body) = request.into_parts();
    let bytes = read_json(&parts, body).await?;
    match serde_json::from_slice(&bytes) {
        Ok(Value::Object(object)) => Ok((object, cookie)),
        Ok(_) => Err(expected("the body is not a JSON object")),
        Err(error) => Err(expected(&error.to_string())),
    }
}

/// `object`'s text field `name`, or the 400 for `shape`.
fn text(object: &Map<String, Value>, name: &str, shape: &str) -> Result<String, ApiError> {
    match object.get(name) {
        Some(Value::String(value)) => Ok(value.clone()),
        Some(_) => Err(ApiError::malformed(format!(
            "expected {shape}: `{name}` is not a string"
        ))),
        None => Err(ApiError::malformed(format!(
            "expected {shape}: `{name}` is missing"
        ))),
    }
}

/// A 409 `not_removable` with `message` (S-19.24).
fn not_removable(message: String) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorType::InvalidRequest,
        "not_removable",
        message,
    )
}

/// `refusal`'s answer (S-19.24), the model's name as `shown` gives it and
/// paths hidden unless `paths`.
fn refused(refusal: Refusal, shown: impl Fn(&str) -> String, paths: bool) -> ApiError {
    let path = |path: &std::path::Path| {
        let text = plain(path);
        if paths { text } else { hide_paths(&text) }
    };
    match refusal {
        Refusal::NotFound => ApiError::new(
            StatusCode::NOT_FOUND,
            ErrorType::InvalidRequest,
            "model_not_found",
            "The model does not exist.",
        ),
        Refusal::NotOnDisk(name) => ApiError::new(
            StatusCode::CONFLICT,
            ErrorType::InvalidRequest,
            "not_on_disk",
            format!("'{}' has no files on disk", shown(&name)),
        ),
        Refusal::SetByPath(name) => not_removable(format!(
            "'{}' was not removed: it is a file you set in gateway.toml; the Gateway does not delete it",
            shown(&name)
        )),
        Refusal::InHfCache(name) => not_removable(format!(
            "'{}' was not removed: it is stored in the Hugging Face cache, outside the Gateway's models folder; it is not removed here",
            shown(&name)
        )),
        Refusal::OtherApp(name, app) => not_removable(format!(
            "'{}' was not removed: it belongs to {app}; the Gateway never deletes another app's files",
            shown(&name)
        )),
        Refusal::NotRemovable(name) => not_removable(format!(
            "'{}' was not removed: the Gateway does not delete it",
            shown(&name)
        )),
        Refusal::ChosenFolder(name) => not_removable(format!(
            "'{}' was not removed: it is in a folder you chose; the Gateway does not delete files there",
            shown(&name)
        )),
        Refusal::NoModelsFolder => not_removable("the models folder does not exist".to_owned()),
        Refusal::Outside(real) => {
            not_removable(format!("{} is outside the models folder", path(&real)))
        }
    }
}

/// 500 `blocking_task_failed`: the disk work failed (C-11.2).
fn task_failed(reason: &str) -> ApiError {
    let message = format!("reading the models folder failed: {reason}");
    tracing::error!("{message}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "blocking_task_failed",
        message,
    )
}

/// `POST /admin/library/remove` (S-19.24).
fn remove(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        match removed(&gate, request).await {
            Ok(body) => answer(
                StatusCode::OK,
                serde_json::to_vec(&body).unwrap_or_default(),
            ),
            Err(error) => error.into_response(),
        }
    })
}

/// [`remove`]'s work: its answer's body, or its refusal.
async fn removed(gate: &Arc<Gate>, request: Request) -> Result<Removed, ApiError> {
    const SHAPE: &str = "{\"model\": \"<name>\"}";
    let (object, cookie) = object(request, SHAPE).await?;
    let given = text(&object, "model", SHAPE)?;
    let library = &gate.library;
    let shown = |name: &str| library.shown(name, cookie);
    let plan = match Arc::clone(library).removal(&given).await {
        Ok(Ok(plan)) => plan,
        Ok(Err(Refusal::NotFound)) => {
            return Err(ApiError::new(
                StatusCode::NOT_FOUND,
                ErrorType::InvalidRequest,
                "model_not_found",
                format!("The model '{given}' does not exist."),
            ));
        }
        Ok(Err(refusal)) => return Err(refused(refusal, shown, cookie)),
        Err(reason) => return Err(task_failed(&reason)),
    };
    let name = plan.name.clone();
    if let Some(repo) = &plan.repo {
        gate.downloads.check_removal(repo, &name, &shown(&name))?;
    }
    let loads_held = gate.loads.unloaded_and_held(&name).await?;
    let downloads_held = match &plan.repo {
        Some(repo) => Some(gate.downloads.hold_removal(repo, &name, &shown(&name))?),
        None => None,
    };
    // The holds go with the disk work, so they last as long as it does,
    // also when the caller goes away meanwhile.
    let holds = (loads_held, downloads_held);
    match Arc::clone(library).remove(name.clone(), holds).await {
        Ok(freed) => Ok(Removed {
            removed: shown(&name),
            freed_bytes: freed,
        }),
        Err(Failure::Refused(refusal)) => Err(refused(refusal, shown, cookie)),
        Err(Failure::Delete(path, error)) => {
            let message = format!("could not delete {}: {error}", plain(&path));
            tracing::error!("{message}");
            Err(ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorType::Server,
                "model_remove_error",
                if cookie {
                    message
                } else {
                    hide_paths(&message)
                },
            ))
        }
        Err(Failure::Task(reason)) => Err(task_failed(&reason)),
    }
}

/// Whether `repo` is a valid repo name: `name` or `owner/name`, each part
/// as S-17.17's rule (S-19.28).
pub(in crate::library) fn valid_repo(repo: &str) -> bool {
    match repo.split_once('/') {
        Some((owner, name)) => repo_part(owner) && repo_part(name),
        None => repo_part(repo),
    }
}

/// Whether `version` is a valid version name (S-19.28): 1 to 512
/// characters, no control character, no surrounding spaces, no empty, `.`
/// or `..` part between `/`.
pub(in crate::library) fn valid_version(version: &str) -> bool {
    (1..=512).contains(&version.chars().count())
        && !version.chars().any(char::is_control)
        && version.trim() == version
        && version
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// A preview body (S-19.28): `repo`, and `version` when it is not blank.
fn preview_body(object: &Map<String, Value>) -> Result<(String, Option<String>), ApiError> {
    const SHAPE: &str = "{\"repo\": \"<org>/<repo>\", \"version\": \"<label>\"}";
    let repo = text(object, "repo", SHAPE)?;
    if !valid_repo(&repo) {
        return Err(ApiError::malformed(format!("Invalid repo: '{repo}'")));
    }
    let version = match object.get("version") {
        None | Some(Value::Null) => None,
        Some(Value::String(version)) if version.trim().is_empty() => None,
        Some(Value::String(version)) if valid_version(version) => Some(version.clone()),
        Some(Value::String(version)) => {
            return Err(ApiError::malformed(format!("Invalid version: '{version}'")));
        }
        Some(_) => {
            return Err(ApiError::malformed(format!(
                "expected {SHAPE}: `version` is not a string"
            )));
        }
    };
    Ok((repo, version))
}

/// `POST /admin/library/remove-preview` (S-19.28).
fn preview(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let previewed = async {
            const SHAPE: &str = "{\"repo\": \"<org>/<repo>\"}";
            let (object, _) = object(request, SHAPE).await?;
            let (repo, version) = preview_body(&object)?;
            let freed = Arc::clone(&gate.library)
                .preview(repo.clone(), version.clone())
                .await
                .map_err(|reason| task_failed(&reason))?;
            Ok::<_, ApiError>(Previewed {
                repo,
                version,
                freed_bytes: freed,
            })
        };
        match previewed.await {
            Ok(body) => answer(
                StatusCode::OK,
                serde_json::to_vec(&body).unwrap_or_default(),
            ),
            Err(error) => error.into_response(),
        }
    })
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
