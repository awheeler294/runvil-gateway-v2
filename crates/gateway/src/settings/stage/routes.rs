//! The staging routes (part 26d): `PUT /admin/config` stages an edit
//! (S-2.7), `GET /admin/config-pending` and `GET /admin/config-dirty`
//! review it (S-2.8), `POST /admin/config-revert` deletes it (S-2.10).
//! `PUT /admin/config?dry_run=true` makes every check and stages nothing
//! (E-1.4); each staged change is credited to its caller (E-1.15).
//! This computer only, with the key or the sign-in cookie (C-10.4); the
//! cross-site check covers them (S-3.18), and the body is read as every
//! route reads one (415, 413, 408). Staging, the review and the revert run
//! one at a time, each within its time limit (decision 13); the dirty
//! check reads only and may be polled.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod answers;
mod embedding;
mod revert;
pub(crate) mod write;

pub(crate) use answers::{late, not_set_up, ok, pending_error, server_error, texts};

use super::dry_run::{self, DryRunAnswer};
use super::review::by::By;
use super::review::{self, Dirty, Pending};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::settings::lock::Late;
use crate::settings::revision;
use write::{Done, Outcome};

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
    scope: Scope::Stage,
    handler: put_config,
    lists_problems: true,
    doc: Operation {
        id: "stage_config",
        description: "Checks an edited configuration and keeps it as a staged edit; nothing takes effect until it is applied. \
            Send the whole configuration as get_config's config: a key as \"***\" keeps the current one, text holding a ${...} reference, anywhere in it, is kept as written only where it already is (one can only be added by editing gateway.toml), other text is a new key saved encrypted, and a key left out or null is removed. \
            Settings only a hand edit may change, and a value an environment variable decides, are refused; every other problem comes in one answer, and a refusal stages nothing. \
            Send the revision of the read the edit was made from (?revision= or If-Match); staging again replaces the staged edit, review_staged_config shows it and revert_staged_config drops it. \
            With ?dry_run=true it stages nothing and answers the changes the review would then show, needing no revision; with ?import=true it stages an export (get_config's config, also from another computer), staging keys it cannot keep without one and keeping settings only a hand edit may change as they are, each listed in the answer.",
        tag: Tag::Settings,
        marks: Marks {
            applies: Applies::Staged,
            restart: true,
            destructive: false,
        },
        path: &[],
        query: &[revision::QUERY, dry_run::QUERY, dry_run::IMPORT],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<StageRequest>,
            example: include_str!("../examples/stage_config-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The edit is staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<StageResult>,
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
    scope: Scope::Read,
    handler: get_pending,
    lists_problems: true,
    doc: Operation {
        id: "review_staged_config",
        description: "Shows the staged edit and what applying it would change: one row per changed setting or entry, with the value in effect, the staged value and when the change would take effect, and whether a restart would be needed. \
            Keys show only as \"***\" or null. It also gives the saved profile selection and the settings' revision (also in ETag), which a write sends back. It changes nothing; to ask cheaply whether anything is staged, use config_dirty.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: &[],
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
    scope: Scope::Read,
    handler: get_dirty,
    lists_problems: true,
    doc: Operation {
        id: "config_dirty",
        description: "Says whether an edit is staged, which settings files it would change and which top-level sections differ. \
            It checks nothing, so a page may ask it often; its revision (also in ETag) changes whenever the settings or the staged edit change. It changes nothing; for the changes themselves, use review_staged_config.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: &[],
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
    scope: Scope::Stage,
    handler: self::revert::post_revert,
    lists_problems: true,
    doc: Operation {
        id: "revert_staged_config",
        description: "Discards the staged edit by deleting its files. The settings file, the saved keys and the profile selection are untouched, and nothing running changes. \
            With nothing staged it deletes nothing. To change the settings, stage a new edit with stage_config. \
            It needs no revision, but one sent is checked.",
        tag: Tag::Settings,
        marks: Marks::DESTRUCTIVE,
        path: &[],
        query: &[revision::QUERY],
        headers: &[revision::HEADER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The staged files deleted.",
            content: Content::Json {
                schema: schema::<revert::RevertAnswer>,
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
    #[schemars(schema_with = "crate::http::registry::operation::settings_file")]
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
    /// For an import, what it left out or kept (E-1.21).
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    imported: Option<super::Imported>,
}

/// `PUT /admin/config`'s answers, for the OpenAPI document only: the
/// staged files, or a dry run's changes (E-1.4).
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "StageResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the route answers each kind itself"
)]
pub(crate) enum StageResult {
    /// The edit is staged.
    Staged(StageAnswer),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}

/// `PUT /admin/config` (S-2.7).
fn put_config(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let (parts, body) = request.into_parts();
        let caller = By::of(&parts.extensions);
        // A write names the revision it was made from (E-1.2); a dry run
        // needs none, so this is read before the body (E-1.4).
        let asked = match dry_run::asked(&parts) {
            Ok(asked) => asked,
            Err(error) => return error.structured().into_response(),
        };
        let body = match read_json(&parts, body).await {
            Ok(body) => body,
            Err(error) => return error.structured().into_response(),
        };
        // S-15.39 step 2, before the edits lock: it asks Hugging Face.
        if let Err(error) = embedding::verify(&gate, &body).await {
            return error.structured().into_response();
        }
        let import = asked.import;
        let written =
            write::staging_write(&gate, (asked, caller), move |_, _| Ok(body), |_, _, _| ()).await;
        match written {
            Ok(Done {
                outcome: Outcome::Staged(staged, imported),
                revision,
                ..
            }) => {
                tracing::info!("staged a settings edit");
                ok(&StageAnswer {
                    staged: texts(staged),
                    revision,
                    imported,
                })
            }
            Ok(Done {
                outcome: Outcome::DryRun(run),
                revision,
                ..
            }) => ok(&DryRunAnswer {
                dry_run: true,
                revision,
                changes: run.changes,
                restart_required: run.restart_required,
                imported: import.then_some(run.imported),
            }),
            Err(failed) => failed.into_response(),
        }
    })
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
            move || {
                view.notice_hand_edits();
                review::pending_now(&view, &staging, running_profile.as_deref(), &|| {})
            }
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

/// `GET /admin/config-dirty` (S-2.8): reads only, without waiting for an
/// edit running.
fn get_dirty(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return not_set_up();
        };
        // A hand edit is noticed only while no edit runs: this never waits.
        let held = view.edits().try_hold();
        let work = tokio::task::spawn_blocking(move || {
            if let Some(_held) = held {
                view.notice_hand_edits();
            }
            review::dirty_now(&view, &staging, &|| {})
        });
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
