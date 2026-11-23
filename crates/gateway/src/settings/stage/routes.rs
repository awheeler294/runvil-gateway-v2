//! The staging routes (part 26d): `PUT /admin/config` stages an edit
//! (S-2.7), `GET /admin/config-pending` and `GET /admin/config-dirty`
//! review it (S-2.8), `POST /admin/config-revert` deletes it (S-2.10).
//! This computer only, with the key or the sign-in cookie (C-10.4); the
//! cross-site check covers them (S-3.18), and the body is read as every
//! route reads one (415, 413, 408). Staging, the review and the revert run
//! one at a time, each within its time limit (decision 13); the dirty
//! check reads only and may be polled.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::review::{self, Dirty, Pending};
use super::{Place, Refusal, files, stage};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route};
use crate::settings::lock::Late;
use crate::settings::revision;

/// How long staging may take, waiting for another edit included: its
/// checks parse every chat template it changes (S-11.20).
const STAGE_WAIT: Duration = Duration::from_secs(60);

/// How long a review or a revert may take.
const DISK_WAIT: Duration = Duration::from_secs(10);

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static STAGE: Route = Route {
    method: "PUT",
    pattern: "/admin/config",
    access: Access::ThisComputerKeyOrCookie,
    handler: put_config,
    doc: Operation {
        id: "stage_config",
        description: "Checks an edited configuration and keeps it as a staged edit; nothing takes effect until it is applied. \
            Send the whole configuration as get_config's config: a key as \"***\" keeps the current one, a ${NAME} reference is written as a reference, other text is a new key saved encrypted, and a key left out or null is removed. \
            Settings only a hand edit may change, and a value an environment variable decides, are refused; every other problem comes in one answer, and a refusal stages nothing. \
            Send the revision of the read the edit was made from (?revision= or If-Match); staging again replaces the staged edit, review_staged_config shows it and revert_staged_config drops it.",
        tag: Tag::Settings,
        marks: Marks {
            applies: Applies::Staged,
            restart: true,
            destructive: false,
        },
        query: &[revision::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<StageRequest>,
            example: include_str!("../examples/stage_config-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The edit is staged.",
            content: Content::Json {
                schema: schema::<StageAnswer>,
                example: include_str!("../examples/stage_config.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PENDING: Route = Route {
    method: "GET",
    pattern: "/admin/config-pending",
    access: Access::ThisComputerKeyOrCookie,
    handler: get_pending,
    doc: Operation {
        id: "review_staged_config",
        description: "Shows the staged edit and what applying it would change: one row per changed setting or entry, with the value in effect, the staged value and when the change would take effect, and whether a restart would be needed. \
            Keys show only as \"***\" or null. It also gives the saved profile selection and the settings' revision (also in ETag), which a write sends back. It changes nothing; to ask cheaply whether anything is staged, use config_dirty.",
        tag: Tag::Settings,
        marks: Marks::READ,
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The staged edit, or none.",
            content: Content::Json {
                schema: schema::<Pending>,
                example: include_str!("../examples/review_staged_config.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static DIRTY: Route = Route {
    method: "GET",
    pattern: "/admin/config-dirty",
    access: Access::ThisComputerKeyOrCookie,
    handler: get_dirty,
    doc: Operation {
        id: "config_dirty",
        description: "Says whether an edit is staged, which settings files it would change and which top-level sections differ. \
            It checks nothing, so a page may ask it often; its revision (also in ETag) changes whenever the settings or the staged edit change. It changes nothing; for the changes themselves, use review_staged_config.",
        tag: Tag::Settings,
        marks: Marks::READ,
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Whether anything is staged.",
            content: Content::Json {
                schema: schema::<Dirty>,
                example: include_str!("../examples/config_dirty.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static REVERT: Route = Route {
    method: "POST",
    pattern: "/admin/config-revert",
    access: Access::ThisComputerKeyOrCookie,
    handler: post_revert,
    doc: Operation {
        id: "revert_staged_config",
        description: "Discards the staged edit by deleting its files. The settings file, the saved keys and the profile selection are untouched, and nothing running changes. \
            With nothing staged it deletes nothing. To change the settings, stage a new edit with stage_config. \
            It needs no revision, but one sent is checked.",
        tag: Tag::Settings,
        marks: Marks::DESTRUCTIVE,
        query: &[revision::QUERY],
        headers: &[revision::HEADER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The staged files deleted.",
            content: Content::Json {
                schema: schema::<RevertAnswer>,
                example: include_str!("../examples/revert_staged_config.json"),
            },
        }],
    },
};

/// `PUT /admin/config`'s body (S-2.7), for the OpenAPI document only: the
/// route reads the body itself, so its refusals keep the spec's codes.
#[derive(Deserialize, JsonSchema)]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the route reads the body itself"
)]
#[schemars(description = "A whole configuration to stage (S-2.7).")]
pub(crate) struct StageRequest {
    /// The whole configuration, as get_config's `config`; other fields of
    /// get_config's answer are ignored.
    pub(crate) config: serde_json::Map<String, serde_json::Value>,
    /// Used only when choosing the embedding model.
    pub(crate) force: Option<bool>,
}

/// `PUT /admin/config`'s answer (S-2.7).
#[derive(Serialize, JsonSchema)]
pub(crate) struct StageAnswer {
    /// Each staged file written.
    staged: Vec<String>,
    /// The settings' revision after this write (E-1.1).
    revision: String,
}

/// `POST /admin/config-revert`'s answer (S-2.10).
#[derive(Serialize, JsonSchema)]
pub(crate) struct RevertAnswer {
    /// Each staged file deleted; empty when nothing was staged.
    reverted: Vec<String>,
    /// The settings' revision after this revert (E-1.1).
    revision: String,
}

/// The paths as text.
pub(crate) fn texts(paths: Vec<PathBuf>) -> Vec<String> {
    paths
        .into_iter()
        .map(|path| path.display().to_string())
        .collect()
}

/// `value` as a 200 JSON answer.
pub(crate) fn ok(value: &impl Serialize) -> Response {
    json(
        StatusCode::OK,
        serde_json::to_vec(value).unwrap_or_default(),
    )
}

/// A 500 with `code`, for the log `reason` and the answer `message`.
pub(crate) fn server_error(
    code: &'static str,
    reason: &str,
    message: impl Into<String>,
) -> Response {
    tracing::error!("{reason}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        code,
        message,
    )
    .into_response()
}

/// 500 `blocking_task_failed` for `what`, which gave no answer (decision
/// 13).
pub(crate) fn late(what: &str, late: &Late) -> Response {
    let reason = match late {
        Late::TimedOut => "it did not finish in time".to_owned(),
        Late::Stopped(why) => format!("the disk work stopped: {why}"),
    };
    let message = format!("{what} failed: {reason}");
    server_error("blocking_task_failed", &message, message.clone())
}

/// 500 for the edit routes when the Gateway was set up without staging
/// (only in tests of other routes).
pub(crate) fn not_set_up() -> Response {
    server_error(
        "config_write_error",
        "the settings routes were set up without the staged files",
        "settings cannot be staged in this run",
    )
}

/// `PUT /admin/config` (S-2.7).
fn put_config(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let (parts, body) = request.into_parts();
        // A write names the revision it was made from (E-1.2).
        let asked = match revision::asked(&parts, true) {
            Ok(asked) => asked,
            Err(error) => return error.into_response(),
        };
        let body = match read_json(&parts, body).await {
            Ok(body) => body,
            Err(error) => return error.into_response(),
        };
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return not_set_up();
        };
        let settings_file = view.settings_file().to_path_buf();
        // Past this, the work gives up before writing (S-2.7: a request that
        // timed out stages nothing).
        let deadline = Instant::now() + STAGE_WAIT;
        let checked = Arc::clone(&view);
        let staged = view
            .edits()
            .run(STAGE_WAIT, move || {
                // Under the lock, so nothing changes between the check and
                // the write.
                revision::check(asked.as_deref(), &checked.revision())?;
                let var = |name: &str| std::env::var(name).ok();
                let var_os = |name: &str| std::env::var_os(name);
                let staged = stage(
                    &Place {
                        settings_file: &settings_file,
                        store: &staging.store,
                        places: &staging.places,
                        var: &var,
                        var_os: &var_os,
                        deadline: Some(deadline),
                    },
                    &body,
                );
                Ok::<_, ApiError>((staged, checked.revision()))
            })
            .await;
        match staged {
            Ok(Ok((Ok(staged), revision))) => {
                tracing::info!("staged a settings edit");
                ok(&StageAnswer {
                    staged: texts(staged),
                    revision,
                })
            }
            Ok(Ok((Err(refusal), _))) => refused(refusal),
            Ok(Err(error)) => error.into_response(),
            Err(why) => late("staging the settings edit", &why),
        }
    })
}

/// The answer for `refusal` (S-2.7).
fn refused(refusal: Refusal) -> Response {
    let unprocessable = |code: &'static str, message: String| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorType::InvalidRequest,
            code,
            message,
        )
        .into_response()
    };
    match refusal {
        Refusal::Malformed(message) => ApiError::malformed(message).into_response(),
        Refusal::Rejected(message) => unprocessable("config_write_rejected", message),
        Refusal::SetByEnvironment(message) => unprocessable("set_by_environment", message),
        Refusal::Unreadable(reason) => server_error(
            "config_read_error",
            &format!("the settings file cannot be read for staging: {reason}"),
            "the settings file cannot be read; the Gateway's log says why",
        ),
        Refusal::Late => late("staging the settings edit", &Late::TimedOut),
        Refusal::NotWritten(reason) => server_error(
            "config_write_error",
            &reason,
            format!("the staged edit could not be saved: {reason}"),
        ),
    }
}

/// `GET /admin/config-pending` (S-2.8).
fn get_pending(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return not_set_up();
        };
        let running_profile = gate.profiles.running().map(str::to_owned);
        let work = {
            let view = Arc::clone(&view);
            move || review::pending_now(&view, &staging, running_profile.as_deref(), &|| {})
        };
        match view.edits().run(DISK_WAIT, work).await {
            Ok(Ok(pending)) => {
                let tag = pending.revision.clone();
                revision::with_etag(ok(&pending), &tag)
            }
            Ok(Err(reason)) => pending_error(&reason),
            Err(why) => late("reading the staged edit", &why),
        }
    })
}

/// 500 `pending_config_error` (S-2.8): an incomplete staged edit says so
/// (revert and stage again); a file that cannot be read is named only in
/// the log.
pub(crate) fn pending_error(reason: &str) -> Response {
    let shown = if reason == files::INCOMPLETE {
        files::INCOMPLETE
    } else {
        "a staged settings file cannot be read; the Gateway's log says why"
    };
    server_error("pending_config_error", reason, shown)
}

/// `GET /admin/config-dirty` (S-2.8): reads only, without waiting for an
/// edit running.
fn get_dirty(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return not_set_up();
        };
        let work = tokio::task::spawn_blocking(move || review::dirty_now(&view, &staging, &|| {}));
        match tokio::time::timeout(DISK_WAIT, work).await {
            Ok(Ok(Ok(dirty))) => {
                let tag = dirty.revision.clone();
                revision::with_etag(ok(&dirty), &tag)
            }
            Ok(Ok(Err(reason))) => pending_error(&reason),
            Ok(Err(error)) => late("reading the staged edit", &Late::Stopped(error.to_string())),
            Err(_) => late("reading the staged edit", &Late::TimedOut),
        }
    })
}

/// `POST /admin/config-revert` (S-2.10).
fn post_revert(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return not_set_up();
        };
        // A revert needs no revision, but one sent is checked (E-1.2).
        let asked = match revision::asked(&request.into_parts().0, false) {
            Ok(asked) => asked,
            Err(error) => return error.into_response(),
        };
        let deadline = Instant::now() + DISK_WAIT;
        // A stale revision cancels no apply either: it is checked before
        // the cancel, and again under the lock.
        if let Some(asked) = asked.as_deref()
            && let Some(answer) = stale_now(&view, asked).await
        {
            return answer;
        }
        let settings_file = view.settings_file().to_path_buf();
        // A revert during an apply cancels the apply first (S-2.9).
        view.edits().cancel_applies();
        let checked = Arc::clone(&view);
        let work = move || {
            revision::check(asked.as_deref(), &checked.revision()).map_err(Err)?;
            if Instant::now() >= deadline {
                return Err(Ok(
                    "it did not start in time; nothing was deleted".to_owned()
                ));
            }
            let reverted = files::revert(&settings_file, &staging.store).map_err(Ok)?;
            Ok((reverted, checked.revision()))
        };
        match view.edits().run(DISK_WAIT, work).await {
            Ok(Ok((reverted, revision))) => {
                if !reverted.is_empty() {
                    tracing::info!("reverted the staged settings edit");
                }
                ok(&RevertAnswer {
                    reverted: texts(reverted),
                    revision,
                })
            }
            Ok(Err(Err(error))) => error.into_response(),
            Ok(Err(Ok(reason))) => server_error("config_write_error", &reason, reason.clone()),
            Err(why) => late("reverting the staged edit", &why),
        }
    })
}

/// The refusal's answer when `asked` is not the revision now (E-1.2),
/// read without the edit lock, or when it cannot be read in time; `None`
/// when it is current.
async fn stale_now(view: &Arc<crate::settings::view::View>, asked: &[String]) -> Option<Response> {
    let read = Arc::clone(view);
    let now = tokio::time::timeout(
        DISK_WAIT,
        tokio::task::spawn_blocking(move || read.revision()),
    )
    .await;
    match now {
        Ok(Ok(now)) => revision::check(Some(asked), &now)
            .err()
            .map(ApiError::into_response),
        Ok(Err(error)) => Some(late(
            "reverting the staged edit",
            &Late::Stopped(error.to_string()),
        )),
        Err(_) => Some(late("reverting the staged edit", &Late::TimedOut)),
    }
}
