//! The local model writes (E-1.6, E-1.8): `POST`, `PUT`, `PATCH` and
//! `DELETE /admin/local-models`, each staged as every staging write is
//! ([`crate::settings::stage::routes::write`]), whether the entry exists
//! (409, 404) decided under the same edit lock. Split from
//! `local_models/routes.rs` to keep it under 500 lines.

use std::sync::{Arc, OnceLock};

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use serde_json::{Map, Value};

use super::answers::{RemovedAnswer, StagedAnswer};
use super::{name_asked, now};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::Credential;
use crate::settings::resources::local_models::{
    Item, OnDisk, Removed, add, one, patch, remove, replace,
};
use crate::settings::resources::{asked, body_of, current, object_body};
use crate::settings::stage::dry_run::DryRunAnswer;
use crate::settings::stage::review::by::By;
use crate::settings::stage::routes::write::{Done, Failed, Outcome, staging_write};
use crate::settings::stage::routes::{ok, pending_error, server_error, texts};
use crate::settings::view::{Staging, View};

/// What a write does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    /// `POST`: adds an entry.
    Add,
    /// `PUT`: replaces one whole.
    Replace,
    /// `PATCH`: a merge patch into one.
    Patch,
    /// `DELETE`: removes one.
    Remove,
}

/// `POST /admin/local-models` (E-1.8).
pub(super) fn post_model(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_model(gate, request, How::Add))
}

/// `PUT /admin/local-models?name=` (E-1.8).
pub(super) fn put_model(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_model(gate, request, How::Replace))
}

/// `PATCH /admin/local-models?name=` (E-1.8).
pub(super) fn patch_model(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_model(gate, request, How::Patch))
}

/// `DELETE /admin/local-models?name=` (E-1.8).
pub(super) fn delete_model(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_model(gate, request, How::Remove))
}

/// The entry's name a write is about, from `?name=` (or, for `POST`, the
/// body `sent`).
///
/// # Errors
///
/// 400 `malformed_request`: `?name=` on a `POST`, or none on the others.
fn named(how: How, given: Option<String>, sent: &Map<String, Value>) -> Result<String, ApiError> {
    match (how, given) {
        (How::Add, Some(_)) => Err(ApiError::malformed(
            "add_local_model takes the entry's name in the body, not ?name=",
        )),
        (How::Add, None) => Ok(sent
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()),
        (_, Some(name)) => Ok(name),
        (_, None) => Err(ApiError::malformed(
            "?name= must name the local model entry",
        )),
    }
}

/// 500 `config_read_error` when the settings cannot be read for a write.
fn read_error(reason: &str) -> ApiError {
    tracing::error!("the settings cannot be read for a local model write: {reason}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "config_read_error",
        "the settings file cannot be read; the Gateway's log says why",
    )
}

/// 500 when the models on disk cannot be read (or not in time) for a
/// `POST`, which then stages nothing: `name` and `reason` go only to the
/// log.
fn disk_error(name: &str, reason: &str) -> ApiError {
    tracing::error!("looking for {name:?} on disk failed: {reason}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "config_read_error",
        "the models on disk could not be read; the Gateway's log says why",
    )
}

/// The entry as a write left it, read under the same lock: none when it
/// is gone; why, when the settings cannot be read.
type Read = Result<Option<Item>, String>;

/// What a write found under the edit lock, for its answer.
#[derive(Default)]
struct Found {
    /// Where the entry is in the list staged (for a refusal's pointers).
    at: OnceLock<usize>,
    /// What a removal removed.
    removed: OnceLock<Removed>,
}

/// A local model write (E-1.6, E-1.8): the name, the revision and the
/// body checked first, a model found on disk looked for (`POST`), then
/// staged as every staging write is.
async fn write_model(gate: Arc<Gate>, request: Request, how: How) -> Response {
    let (parts, body) = request.into_parts();
    let caller = By::of(parts.extensions.get::<Credential>());
    let given = match name_asked(&parts) {
        Ok(given) => given,
        Err(error) => return error.into_response(),
    };
    let asked = match asked(&parts) {
        Ok(asked) => asked,
        Err(error) => return error.structured().into_response(),
    };
    let sent = if how == How::Remove {
        Ok(Map::new())
    } else {
        match read_json(&parts, body).await {
            Ok(bytes) => object_body(&bytes, "a local model entry's keys"),
            Err(error) => Err(error),
        }
    };
    let sent = match sent {
        Ok(sent) => sent,
        Err(error) => return error.structured().into_response(),
    };
    let name = match named(how, given, &sent) {
        Ok(name) => name,
        Err(error) => return error.structured().into_response(),
    };
    let on_disk: Option<OnDisk> = if how == How::Add && !name.is_empty() {
        match Arc::clone(&gate.library).on_disk(&name).await {
            Ok(found) => found,
            Err(reason) => return disk_error(&name, &reason).into_response(),
        }
    } else {
        None
    };
    let found = Arc::new(Found::default());
    let make = {
        let (found, name) = (Arc::clone(&found), name.clone());
        move |view: &View, staging: &Staging| {
            let mut doc =
                current(view.settings_file(), &staging.store).map_err(|why| read_error(&why))?;
            match how {
                How::Add => {
                    let _ = found.at.set(add(&mut doc, sent, on_disk.as_ref())?);
                }
                How::Replace => {
                    let _ = found.at.set(replace(&mut doc, &name, sent)?);
                }
                How::Patch => {
                    let _ = found.at.set(patch(&mut doc, &name, &Value::Object(sent))?);
                }
                How::Remove => {
                    let _ = found.removed.set(remove(&mut doc, &name)?);
                }
            }
            Ok(body_of(&doc))
        }
    };
    let after = {
        let name = name.clone();
        move |view: &View, staging: &Staging, running: Option<&str>| {
            let read = now(view, staging, running)?;
            Ok::<_, String>(
                one(&read.current, &read.running, &read.rows, &name).map(|(item, _)| item),
            )
        }
    };
    let done = staging_write(&gate, (asked, caller), make, after).await;
    answer(how, done, &found)
}

/// The answer of the write `how` that ended as `done`, with what it
/// found under the edit lock: 201 for an entry added, 200 otherwise; a
/// refusal points into the entry sent (E-1.5).
fn answer(how: How, done: Result<Done<Read>, Failed>, found: &Found) -> Response {
    match done {
        Ok(Done {
            outcome: Outcome::DryRun(run),
            revision,
            ..
        }) => ok(&DryRunAnswer {
            dry_run: true,
            revision,
            changes: run.changes,
            restart_required: run.restart_required,
            imported: None,
        }),
        Ok(Done {
            outcome: Outcome::Staged(staged, _),
            revision,
            after,
        }) => {
            tracing::info!("staged a local model edit");
            let staged = texts(staged);
            match (how, after, found.removed.get()) {
                (How::Remove, _, Some(removed)) => ok(&RemovedAnswer {
                    staged,
                    revision,
                    removed: removed.clone(),
                }),
                (_, Some(Err(reason)), _) => pending_error(&reason),
                (How::Add, Some(Ok(Some(local_model))), _) => {
                    let answer = StagedAnswer {
                        staged,
                        revision,
                        local_model,
                    };
                    json(
                        StatusCode::CREATED,
                        serde_json::to_vec(&answer).unwrap_or_default(),
                    )
                }
                (How::Replace | How::Patch, Some(Ok(Some(local_model))), _) => ok(&StagedAnswer {
                    staged,
                    revision,
                    local_model,
                }),
                _ => server_error(
                    "config_write_error",
                    "a local model write staged without its answer",
                    "the edit was staged; read the local model entries again",
                ),
            }
        }
        Err(failed) => {
            // A removal sends no entry: every problem is about the request
            // as a whole (`""`, decision 414); `\0` starts no pointer.
            let from = found
                .at
                .get()
                .map_or_else(|| "\0".to_owned(), |at| format!("/config/local_model/{at}"));
            failed.repointed(&from).into_response()
        }
    }
}

#[cfg(test)]
#[path = "write-tests.rs"]
mod tests;
