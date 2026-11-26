//! How the alias and profile routes read and write (E-1.6, E-1.11,
//! E-1.12), shared by both: a read runs under the edit lock within its
//! time limit, a write as every staging write does
//! ([`crate::settings::stage::routes::write`]), whether the entry exists
//! (409, 404) decided under the same lock, on the settings as they are
//! then. The routes themselves are signed up by
//! [`crate::settings::resources::aliases`] and
//! [`crate::settings::resources::profiles`], which shape the answers.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{Map, Value};

use super::{Item, Kind, add, listing, one, patch, remove, replace};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType};
use crate::http::registry::{Credential, Params};
use crate::settings::resources::local_models::routes::name_in_query;
use crate::settings::resources::{asked, body_of, current, object_body};
use crate::settings::stage::dry_run::DryRunAnswer;
use crate::settings::stage::review::{self, by::By, rows::Change};
use crate::settings::stage::routes::write::{Done, Failed, Outcome, staging_write};
use crate::settings::stage::routes::{late, not_set_up, pending_error, server_error, texts};
use crate::settings::view::{Staging, View, config};

/// How long a read may take, waiting for an edit included.
const DISK_WAIT: Duration = Duration::from_secs(10);

/// The answer a route gives instead, when a read or write cannot go on
/// (boxed: an answer is large).
pub(crate) type Instead = Box<Response>;

/// `error` as the answer to give instead.
fn boxed(error: ApiError) -> Instead {
    Box::new(error.into_response())
}

/// The settings as they read now: the revision first, then the content
/// (E-1.2).
struct Now {
    /// The revision (E-1.1).
    revision: String,
    /// The settings as they will be (the staged edit, else the file).
    current: Map<String, Value>,
    /// The settings file running.
    running: Map<String, Value>,
    /// The rows from what runs to `current`.
    rows: Vec<Change>,
}

/// The settings as they read now, with the profile `running_profile`
/// running; why, when a file cannot be read.
fn now(view: &View, staging: &Staging, running_profile: Option<&str>) -> Result<Now, String> {
    let revision = view.revision();
    let current = current(view.settings_file(), &staging.store)?;
    let rows = review::rows_now(view, staging, running_profile)?;
    let live = staging.live.get();
    let running = config::object(live.written.table(), &|text| text.to_owned());
    Ok(Now {
        revision,
        current,
        running,
        rows,
    })
}

/// The entry's name in the path of `request` (its `{name}` piece),
/// decoded ([`decoded`]).
///
/// # Errors
///
/// 400 `malformed_request` when it is not UTF-8 once decoded.
fn name_in_path(request: &Request) -> Result<String, ApiError> {
    let raw = request
        .extensions()
        .get::<Params>()
        .and_then(|params| params.get("name"))
        .unwrap_or_default();
    decoded(raw)
}

/// A path piece `raw` decoded: `%XX` a byte, `+` itself.
///
/// # Errors
///
/// 400 `malformed_request` when it is not UTF-8 once decoded.
fn decoded(raw: &str) -> Result<String, ApiError> {
    crate::auth::decode(&raw.replace('+', "%2B"))
        .ok_or_else(|| ApiError::malformed("the name in the path is not valid text").structured())
}

/// The settings as they read now, under the edit lock within the read's
/// time limit, a hand edit noticed first.
///
/// # Errors
///
/// The answer to give instead: 500 or 503 when the settings cannot be
/// read (in time).
async fn read_now(gate: &Arc<Gate>, kind: &'static Kind) -> Result<Now, Instead> {
    let view = Arc::clone(&gate.view);
    let Some(staging) = view.staging().cloned() else {
        return Err(Box::new(not_set_up()));
    };
    let running_profile = gate.profiles.running().map(str::to_owned);
    let work = {
        let view = Arc::clone(&view);
        move || {
            view.notice_hand_edits();
            now(&view, &staging, running_profile.as_deref())
        }
    };
    match view.edits().run(DISK_WAIT, work).await {
        Ok(Ok(read)) => Ok(read),
        Ok(Err(reason)) => Err(Box::new(pending_error(&reason))),
        Err(why) => Err(Box::new(late(
            &format!("reading the {} entries", kind.what),
            &why,
        ))),
    }
}

/// Every entry of `kind` as [`listing`] gives them, with the revision.
///
/// # Errors
///
/// The answer to give instead ([`read_now`]).
pub(crate) async fn read_all(
    gate: &Arc<Gate>,
    kind: &'static Kind,
) -> Result<(String, Vec<Item>), Instead> {
    let read = read_now(gate, kind).await?;
    let items = listing(kind, &read.current, &read.running, &read.rows);
    Ok((read.revision, items))
}

/// The entry of `kind` the path of `request` names, as [`one`] gives it
/// (with how it runs), and the revision.
///
/// # Errors
///
/// The answer to give instead: 400 for a name that is not text, 404 for
/// no such entry, or [`read_now`]'s.
pub(crate) async fn read_one(
    gate: &Arc<Gate>,
    kind: &'static Kind,
    request: Request,
) -> Result<(String, Item, Option<Map<String, Value>>), Instead> {
    let name = name_in_path(&request).map_err(boxed)?;
    drop(request);
    read_named(gate, kind, name).await
}

/// The entry of `kind` named `name`, as [`read_one`] gives it.
///
/// # Errors
///
/// As [`read_one`]'s.
pub(crate) async fn read_named(
    gate: &Arc<Gate>,
    kind: &'static Kind,
    name: String,
) -> Result<(String, Item, Option<Map<String, Value>>), Instead> {
    let read = read_now(gate, kind).await?;
    match one(kind, &read.current, &read.running, &read.rows, &name) {
        Some((item, running)) => Ok((read.revision, item, running)),
        None => Err(boxed(kind.not_found(&name))),
    }
}

/// What a write does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum How {
    /// `POST`: adds an entry.
    Add,
    /// `PUT`: replaces one whole.
    Replace,
    /// `PATCH`: a merge patch into one.
    Patch,
    /// `DELETE`: removes one.
    Remove,
}

/// What a write did.
pub(crate) enum Wrote {
    /// The entry is staged (`POST`, `PUT`, `PATCH`).
    Staged {
        /// Each staged file written.
        staged: Vec<String>,
        /// The revision after the write.
        revision: String,
        /// The entry as staged.
        item: Item,
    },
    /// The entry's removal is staged.
    Removed {
        /// Each staged file written.
        staged: Vec<String>,
        /// The revision after the write.
        revision: String,
        /// The entry's name as it was written.
        name: String,
        /// What was removed with it ([`Kind::also_removes`]).
        also: Vec<String>,
    },
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}

/// 500 `config_read_error` when the settings cannot be read for a write.
fn read_error(kind: &Kind, reason: &str) -> ApiError {
    tracing::error!(
        "the settings cannot be read for a write to the {} entries: {reason}",
        kind.what
    );
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "config_read_error",
        "the settings file cannot be read; the Gateway's log says why",
    )
}

/// What a write found under the edit lock, for its answer.
#[derive(Default)]
struct Found {
    /// Where the entry is in the list staged (for a refusal's pointers).
    at: OnceLock<usize>,
    /// The name of the entry a removal removed, as written, and what it
    /// removed with it.
    removed: OnceLock<(String, Vec<String>)>,
}

/// The entry's name a write of `kind` is about: the path's (`given`), or
/// for a kind named by `?name=`, that (`asked`); for `POST`, the body's
/// (`sent`).
///
/// # Errors
///
/// 400 `malformed_request`: `?name=` on a `POST`, or none on the others.
fn named(
    kind: &Kind,
    how: How,
    given: Option<String>,
    sent: &Map<String, Value>,
) -> Result<String, ApiError> {
    match (how, given) {
        (How::Add, Some(_)) if kind.by_query => Err(ApiError::malformed(format!(
            "a new {} takes its name in the body, not ?name=",
            kind.what
        ))),
        (How::Add, _) => Ok(sent
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()),
        (_, Some(name)) => Ok(name),
        (_, None) => Err(ApiError::malformed(format!(
            "?name= must name the {}",
            kind.what
        ))),
    }
}

/// A write of `kind` (E-1.6): the name (from the path, or the body for
/// `POST`), the revision and the body checked first, then staged as every
/// staging write is.
///
/// # Errors
///
/// The answer to give instead: every refusal, a refusal's pointers into
/// the entry sent (E-1.5; a removal's at `""`).
pub(crate) async fn write(
    gate: &Arc<Gate>,
    request: Request,
    kind: &'static Kind,
    how: How,
) -> Result<Wrote, Instead> {
    let given = if kind.by_query {
        name_in_query(request.uri().query().unwrap_or_default()).map_err(boxed)?
    } else if how == How::Add {
        None
    } else {
        Some(name_in_path(&request).map_err(boxed)?)
    };
    let (parts, body) = request.into_parts();
    let caller = By::of(parts.extensions.get::<Credential>());
    let asked = asked(&parts).map_err(|error| boxed(error.structured()))?;
    let sent = if how == How::Remove {
        Ok(Map::new())
    } else {
        match read_json(&parts, body).await {
            Ok(bytes) => object_body(&bytes, &format!("the {} entry's keys", kind.what)),
            Err(error) => Err(error),
        }
    };
    let sent = sent.map_err(|error| boxed(error.structured()))?;
    let name = named(kind, how, given, &sent).map_err(|error| boxed(error.structured()))?;
    let found = Arc::new(Found::default());
    let make = {
        let (found, name) = (Arc::clone(&found), name.clone());
        move |view: &View, staging: &Staging| {
            let mut doc = current(view.settings_file(), &staging.store)
                .map_err(|why| read_error(kind, &why))?;
            match how {
                How::Add => {
                    let _ = found.at.set(add(kind, &mut doc, sent)?);
                }
                How::Replace => {
                    let _ = found.at.set(replace(kind, &mut doc, &name, sent)?);
                }
                How::Patch => {
                    let changes = Value::Object(sent);
                    let _ = found.at.set(patch(kind, &mut doc, &name, &changes)?);
                }
                How::Remove => {
                    let written = remove(kind, &mut doc, &name)?;
                    let also = kind
                        .also_removes
                        .map_or_else(Vec::new, |also| also(&mut doc, &written));
                    let _ = found.removed.set((written, also));
                }
            }
            Ok(body_of(&doc))
        }
    };
    let after = move |view: &View, staging: &Staging, running: Option<&str>| {
        let read = now(view, staging, running)?;
        Ok::<_, String>(
            one(kind, &read.current, &read.running, &read.rows, &name).map(|(item, _)| item),
        )
    };
    let done = staging_write(gate, (asked, caller), make, after).await;
    wrote(kind, done, &found)
}

/// What the write that ended as `done` did, with what it found under the
/// edit lock; a refusal points into the entry sent (E-1.5).
fn wrote(
    kind: &Kind,
    done: Result<Done<Result<Option<Item>, String>>, Failed>,
    found: &Found,
) -> Result<Wrote, Instead> {
    match done {
        Ok(Done {
            outcome: Outcome::DryRun(run),
            revision,
            ..
        }) => Ok(Wrote::DryRun(DryRunAnswer {
            dry_run: true,
            revision,
            changes: run.changes,
            restart_required: run.restart_required,
            imported: None,
        })),
        Ok(Done {
            outcome: Outcome::Staged(staged, _),
            revision,
            after,
        }) => {
            tracing::info!("staged an edit of the {} entries", kind.what);
            let staged = texts(staged);
            match (found.removed.get(), after) {
                (Some((name, also)), _) => Ok(Wrote::Removed {
                    staged,
                    revision,
                    name: name.clone(),
                    also: also.clone(),
                }),
                (None, Some(Err(reason))) => Err(Box::new(pending_error(&reason))),
                (None, Some(Ok(Some(item)))) => Ok(Wrote::Staged {
                    staged,
                    revision,
                    item,
                }),
                _ => Err(Box::new(server_error(
                    "config_write_error",
                    &format!(
                        "a write to the {} entries staged without its answer",
                        kind.what
                    ),
                    format!("the edit was staged; read the {} entries again", kind.what),
                ))),
            }
        }
        Err(failed) => {
            // A removal sends no entry: every problem is about the request
            // as a whole (`""`, decision 414); `\0` starts no pointer.
            let from = found.at.get().map_or_else(
                || "\0".to_owned(),
                |at| format!("/config/{}/{at}", kind.section),
            );
            Err(Box::new(failed.repointed(&from).into_response()))
        }
    }
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
