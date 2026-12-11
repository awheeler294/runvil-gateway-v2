//! Profiles (E-1.12; feature 37a, part 37a-g): `POST /admin/profiles`,
//! and `GET`, `PUT`, `PATCH` and `DELETE /admin/profiles/{name}`, the
//! `[[profile]]` entries (S-2.5) read and changed one at a time as
//! [`super::named`] says. `GET /admin/profiles` stays the contract's list
//! (C-7.1) and `POST /admin/switch-profile` the way to choose the profile
//! the next start uses (C-7.3), both in [`crate::settings::routes`];
//! removing the saved profile leaves `gateway.state.toml` alone, so the
//! next start boots with no profile (C-12.2). This computer only, with the
//! key or the sign-in cookie (S-3.4; `POST` too, though any admitted peer
//! may read the list); the cross-site check covers the writes (S-3.18) and
//! a body is read as every route reads one (415, 413, 408). The routes are
//! signed up in [`routes`]; this module gives their answers.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::named::routes::{How, Wrote, read_one, write};
use super::named::{Item, PROFILE, resource_named_dtos};
use crate::http::Gate;
use crate::http::error::json;
use crate::settings::revision;
use crate::settings::stage::dry_run::DryRunAnswer;
use crate::settings::stage::routes::ok;

mod routes;

/// A profile, or a merge patch of one, sent to a write, for the OpenAPI
/// document only: the routes read the body themselves.
#[derive(Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(
    rename = "ProfileValues",
    description = "A [[profile]] entry's keys: name and models, the [[local_model]] and [[stt_model]] entries it loads at start-up, in order."
)]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes read the body themselves"
)]
pub(crate) struct ProfileValues(Map<String, Value>);

resource_named_dtos!(
    item: Item,
    field: profile,
    noun: "profile",
    one_doc: "One profile (E-1.12).",
    removed_doc: "What a removal removed (E-1.6).",
    removed_answer_doc: "A removal's answer (E-1.6).",
    removed_field_doc: "The profile removed.",
    one_rename: "Profile",
    staged_rename: "ProfileStaged",
    removed_rename: "ProfileRemoved",
    removed_staged_rename: "ProfileRemovedStaged",
    write_result_rename: "ProfileWriteResult",
    remove_result_rename: "ProfileRemoveResult"
);

/// `GET /admin/profiles/{name}` (E-1.12).
fn get(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        match read_one(&gate, &PROFILE, request).await {
            Ok((revision, profile, running)) => {
                let answer = ok(&OneAnswer {
                    revision: revision.clone(),
                    profile,
                    running,
                });
                revision::with_etag(answer, &revision)
            }
            Err(response) => *response,
        }
    })
}

/// `POST /admin/profiles` (E-1.12).
fn post(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_profile(gate, request, How::Add))
}

/// `PUT /admin/profiles/{name}` (E-1.12).
fn put(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_profile(gate, request, How::Replace))
}

/// `PATCH /admin/profiles/{name}` (E-1.12).
fn patch(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_profile(gate, request, How::Patch))
}

/// `DELETE /admin/profiles/{name}` (E-1.12).
fn delete(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_profile(gate, request, How::Remove))
}

/// A profile write, answered 201 for a profile added, 200 otherwise.
async fn write_profile(gate: Arc<Gate>, request: Request, how: How) -> Response {
    match write(&gate, request, &PROFILE, how).await {
        Ok(Wrote::Staged {
            staged,
            revision,
            item,
        }) => {
            let answer = StagedAnswer {
                staged,
                revision,
                profile: item,
            };
            if how == How::Add {
                json(
                    StatusCode::CREATED,
                    serde_json::to_vec(&answer).unwrap_or_default(),
                )
            } else {
                ok(&answer)
            }
        }
        Ok(Wrote::Removed {
            staged,
            revision,
            name,
            ..
        }) => ok(&RemovedAnswer {
            staged,
            revision,
            removed: Removed { profile: name },
        }),
        Ok(Wrote::DryRun(run)) => ok(&run),
        Err(response) => *response,
    }
}
