//! Live transcription model entries (E-1.13; feature 37, for 32): the
//! `[[stt_model]]` entries (S-23.3) read and changed one at a time through
//! the shared engine ([`super::named`]), each named by `?name=`, as the
//! online model entries are ([`super::online_models`]):
//!
//! - Names are matched exactly; a name any model entry already has
//!   (`[[local_model]]`, `[[model]]` or `[[stt_model]]`) is 409
//!   `stt_model_exists`; no such entry is 404 `stt_model_not_found`.
//! - A `name` in the body other than `?name=`'s is 400: no renaming.
//! - `DELETE` also removes the entry from every profile's `models`; a
//!   profile left with a final speech model and no interim one is refused
//!   by S-23.3's check, in its words.
//! - No field is a secret. Changes take effect at the next start (S-2.9).
//!
//! The `[stt]` section itself is `/admin/settings/stt` (E-1.7).
//!
//! The routes: `GET` and `POST /admin/stt-models`, and `GET`, `PUT`,
//! `PATCH` and `DELETE /admin/stt-models?name=`. This computer only, with
//! the key or the sign-in cookie (S-3.4); the cross-site check covers them
//! (S-3.18). They are signed up in [`routes`]; this module gives their
//! answers.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::local_models::drop_from_profiles;
use super::local_models::routes::name_in_query;
use super::named::routes::{How, Wrote, read_all, read_named, write};
use super::named::{Item, Kind};
use crate::http::Gate;
use crate::http::error::json;
use crate::settings::revision;
use crate::settings::stage::dry_run::DryRunAnswer;
use crate::settings::stage::routes::ok;

mod routes;

/// Live transcription model entries (E-1.13, S-23.3).
pub(crate) const STT_MODEL: Kind = Kind {
    section: "stt_model",
    what: "speech model",
    one: "a model entry",
    not_found: "stt_model_not_found",
    exists: "stt_model_exists",
    loose: false,
    taken: &["local_model", "model", "stt_model"],
    by_query: true,
    also_removes: Some(drop_from_profiles),
};

/// An entry, or a merge patch of one, sent to a write, for the OpenAPI
/// document only: the routes read the body themselves.
#[derive(Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(
    rename = "SttModelValues",
    description = "A [[stt_model]] entry's keys, as get_config's config has them: name, role (interim or final), source, sha256, and the accepted vram_gb and dominion."
)]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes read the body themselves"
)]
pub(crate) struct SttModelValues(Map<String, Value>);

/// The list (E-1.13).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "SttModels")]
pub(crate) struct ListAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    revision: String,
    /// The entries in file order, then those the staged edit removes.
    stt_models: Vec<Item>,
}

/// One entry (E-1.13).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "SttModel")]
pub(crate) struct OneAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    revision: String,
    /// The entry as it will be once applied.
    stt_model: Item,
    /// The entry as in effect now; null when it does not run.
    running: Option<Map<String, Value>>,
}

/// A read's answers.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "SttModelsRead")]
pub(crate) enum ReadAnswer {
    /// Every entry.
    List(ListAnswer),
    /// The one `?name=` names.
    One(OneAnswer),
}

/// A write's answer (E-1.6).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "SttModelStaged")]
pub(crate) struct StagedAnswer {
    /// Each staged file written.
    staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    revision: String,
    /// The entry as staged.
    stt_model: Item,
}

/// What a removal removed (E-1.13).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "SttModelRemoved")]
pub(crate) struct Removed {
    /// The entry's name, as it was written.
    stt_model: String,
    /// The profiles whose `models` named it.
    profiles: Vec<String>,
}

/// A removal's answer (E-1.13).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "SttModelRemovedStaged")]
pub(crate) struct RemovedAnswer {
    /// Each staged file written.
    staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    revision: String,
    /// The entry and the profiles changed.
    removed: Removed,
}

/// A write's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "SttModelWriteResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes answer each kind themselves"
)]
pub(crate) enum WriteResult {
    /// The entry is staged.
    Staged(StagedAnswer),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}

/// A removal's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "SttModelRemoveResult")]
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

/// `GET /admin/stt-models`, with or without `?name=` (E-1.13).
fn get(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let asked = name_in_query(request.uri().query().unwrap_or_default());
        drop(request);
        let read =
            match asked {
                Err(error) => return error.into_response(),
                Ok(None) => read_all(&gate, &STT_MODEL)
                    .await
                    .map(|(revision, stt_models)| {
                        let answer = ReadAnswer::List(ListAnswer {
                            revision: revision.clone(),
                            stt_models,
                        });
                        (revision, answer)
                    }),
                Ok(Some(name)) => read_named(&gate, &STT_MODEL, name).await.map(
                    |(revision, stt_model, running)| {
                        let answer = ReadAnswer::One(OneAnswer {
                            revision: revision.clone(),
                            stt_model,
                            running,
                        });
                        (revision, answer)
                    },
                ),
            };
        match read {
            Ok((revision, answer)) => revision::with_etag(ok(&answer), &revision),
            Err(response) => *response,
        }
    })
}

/// `POST /admin/stt-models` (E-1.13).
fn post(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_stt_model(gate, request, How::Add))
}

/// `PUT /admin/stt-models?name=` (E-1.13).
fn put(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_stt_model(gate, request, How::Replace))
}

/// `PATCH /admin/stt-models?name=` (E-1.13).
fn patch(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_stt_model(gate, request, How::Patch))
}

/// `DELETE /admin/stt-models?name=` (E-1.13).
fn delete(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_stt_model(gate, request, How::Remove))
}

/// A live transcription model write, answered 201 for an entry added, 200
/// otherwise.
async fn write_stt_model(gate: Arc<Gate>, request: Request, how: How) -> Response {
    match write(&gate, request, &STT_MODEL, how).await {
        Ok(Wrote::Staged {
            staged,
            revision,
            item,
        }) => {
            let answer = StagedAnswer {
                staged,
                revision,
                stt_model: item,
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
            also,
        }) => ok(&RemovedAnswer {
            staged,
            revision,
            removed: Removed {
                stt_model: name,
                profiles: also,
            },
        }),
        Ok(Wrote::DryRun(run)) => ok(&run),
        Err(response) => *response,
    }
}

#[cfg(test)]
#[path = "stt_models-tests.rs"]
mod tests;
