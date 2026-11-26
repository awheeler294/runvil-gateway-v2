//! Aliases (E-1.11; feature 37a, part 37a-g): `GET` and `POST
//! /admin/aliases`, and `GET`, `PUT`, `PATCH` and `DELETE
//! /admin/aliases/{name}`, the `[[alias]]` entries (S-9.12) read and
//! changed one at a time as [`super::named`] says. This computer only,
//! with the key or the sign-in cookie (S-3.4); the cross-site check covers
//! the writes (S-3.18) and a body is read as every route reads one (415,
//! 413, 408). The routes are signed up in [`routes`]; this module gives
//! their answers.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::named::routes::{How, Wrote, read_all, read_one, write};
use super::named::{ALIAS, Item};
use crate::http::Gate;
use crate::http::error::json;
use crate::settings::revision;
use crate::settings::stage::dry_run::DryRunAnswer;
use crate::settings::stage::routes::ok;

mod routes;

/// An alias, or a merge patch of one, sent to a write, for the OpenAPI
/// document only: the routes read the body themselves.
#[derive(Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(
    rename = "AliasValues",
    description = "An [[alias]] entry's keys: name (1 to 64 letters, digits, '.', '_' or '-') and model, the model it stands for."
)]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes read the body themselves"
)]
pub(crate) struct AliasValues(Map<String, Value>);

/// The list (E-1.11).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "Aliases")]
pub(crate) struct ListAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    revision: String,
    /// The aliases in file order, then those the staged edit removes.
    aliases: Vec<Item>,
}

/// One alias (E-1.11).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "Alias")]
pub(crate) struct OneAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    revision: String,
    /// The alias as it will be once applied.
    alias: Item,
    /// The alias as in effect now; null when it does not run.
    running: Option<Map<String, Value>>,
}

/// A write's answer (E-1.6).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "AliasStaged")]
pub(crate) struct StagedAnswer {
    /// Each staged file written.
    staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    revision: String,
    /// The alias as staged.
    alias: Item,
}

/// What a removal removed (E-1.6).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "AliasRemoved")]
pub(crate) struct Removed {
    /// The alias's name, as it was written.
    alias: String,
}

/// A removal's answer (E-1.6).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "AliasRemovedStaged")]
pub(crate) struct RemovedAnswer {
    /// Each staged file written.
    staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    revision: String,
    /// The alias removed.
    removed: Removed,
}

/// A write's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "AliasWriteResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes answer each kind themselves"
)]
pub(crate) enum WriteResult {
    /// The alias is staged.
    Staged(StagedAnswer),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}

/// A removal's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "AliasRemoveResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes answer each kind themselves"
)]
pub(crate) enum RemoveResult {
    /// The removal is staged.
    Removed(RemovedAnswer),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}

/// `GET /admin/aliases` (E-1.11).
fn list(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        match read_all(&gate, &ALIAS).await {
            Ok((revision, aliases)) => {
                let answer = ok(&ListAnswer {
                    revision: revision.clone(),
                    aliases,
                });
                revision::with_etag(answer, &revision)
            }
            Err(response) => *response,
        }
    })
}

/// `GET /admin/aliases/{name}` (E-1.11).
fn get(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        match read_one(&gate, &ALIAS, request).await {
            Ok((revision, alias, running)) => {
                let answer = ok(&OneAnswer {
                    revision: revision.clone(),
                    alias,
                    running,
                });
                revision::with_etag(answer, &revision)
            }
            Err(response) => *response,
        }
    })
}

/// `POST /admin/aliases` (E-1.11).
fn post(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_alias(gate, request, How::Add))
}

/// `PUT /admin/aliases/{name}` (E-1.11).
fn put(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_alias(gate, request, How::Replace))
}

/// `PATCH /admin/aliases/{name}` (E-1.11).
fn patch(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_alias(gate, request, How::Patch))
}

/// `DELETE /admin/aliases/{name}` (E-1.11).
fn delete(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_alias(gate, request, How::Remove))
}

/// An alias write, answered 201 for an alias added, 200 otherwise.
async fn write_alias(gate: Arc<Gate>, request: Request, how: How) -> Response {
    match write(&gate, request, &ALIAS, how).await {
        Ok(Wrote::Staged {
            staged,
            revision,
            item,
        }) => {
            let answer = StagedAnswer {
                staged,
                revision,
                alias: item,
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
            removed: Removed { alias: name },
        }),
        Ok(Wrote::DryRun(run)) => ok(&run),
        Err(response) => *response,
    }
}
