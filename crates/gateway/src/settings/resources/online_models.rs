//! Online model entries (E-1.9; feature 29a, part 29a-2 c): the `[[model]]`
//! entries (S-16.2) read and changed one at a time through the shared
//! engine ([`super::named`]), each named by `?name=` (a name holds `/`).
//! They follow the local model entries' rules (decision 466):
//!
//! - Names are matched exactly; a name any model entry already has
//!   (`[[local_model]]`, `[[model]]` or `[[stt_model]]`) is 409
//!   `model_entry_exists`; no such entry is 404 `model_entry_not_found`.
//! - A `name` in the body other than `?name=`'s is 400: no renaming.
//! - `DELETE` also removes every alias pointing at the entry, as
//!   disconnecting does (S-16.28); it never touches the connection.
//!
//! Connecting a provider and adding its models from the cloud model sheet
//! stays `POST /admin/endpoints/{id}` (S-16.27).
//!
//! The routes: `GET` and `POST /admin/models`, and `GET`, `PUT`, `PATCH`
//! and `DELETE /admin/models?name=`. This computer only, with the key or
//! the sign-in cookie (S-3.4); the cross-site check covers them (S-3.18)
//! and a body is read as every route reads one (415, 413, 408). They are
//! signed up in [`routes`]; this module gives their answers.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::local_models::routes::name_in_query;
use super::named::routes::{How, Wrote, read_all, read_named, write};
use super::named::{Item, Kind};
use crate::http::Gate;
use crate::http::error::json;
use crate::settings::revision;
use crate::settings::stage::dry_run::DryRunAnswer;
use crate::settings::stage::routes::ok;

mod routes;

/// Online model entries (E-1.9, S-16.2).
pub(crate) const MODEL: Kind = Kind {
    section: "model",
    what: "online model",
    one: "a model entry",
    not_found: "model_entry_not_found",
    exists: "model_entry_exists",
    loose: false,
    taken: &["local_model", "model", "stt_model"],
    by_query: true,
    also_removes: Some(drop_aliases),
};

/// Removes from `doc` every alias whose `model`, spaces trimmed, is
/// exactly `name` (S-16.28's rule); a list left empty goes. Their names.
pub(crate) fn drop_aliases(doc: &mut Map<String, Value>, name: &str) -> Vec<String> {
    let mut gone = Vec::new();
    if let Some(Value::Array(items)) = doc.get_mut("alias") {
        items.retain(|alias| {
            let points = alias.get("model").and_then(Value::as_str).map(str::trim) == Some(name);
            if points {
                let named = alias.get("name").and_then(Value::as_str);
                gone.push(named.unwrap_or_default().trim().to_owned());
            }
            !points
        });
        if items.is_empty() {
            doc.remove("alias");
        }
    }
    gone
}

/// An entry, or a merge patch of one, sent to a write, for the OpenAPI
/// document only: the routes read the body themselves.
#[derive(Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(
    rename = "OnlineModelValues",
    description = "A [[model]] entry's keys, as get_config's config has them: name, kind, description, context, thinking, upstream, endpoints and the capability fields."
)]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes read the body themselves"
)]
pub(crate) struct ModelValues(Map<String, Value>);

/// The list (E-1.9).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "OnlineModels")]
pub(crate) struct ListAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    revision: String,
    /// The entries in file order, then those the staged edit removes.
    models: Vec<Item>,
}

/// One entry (E-1.9).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "OnlineModel")]
pub(crate) struct OneAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    revision: String,
    /// The entry as it will be once applied.
    model: Item,
    /// The entry as in effect now; null when it does not run.
    running: Option<Map<String, Value>>,
}

/// A read's answers.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "OnlineModelsRead")]
pub(crate) enum ReadAnswer {
    /// Every entry.
    List(ListAnswer),
    /// The one `?name=` names.
    One(OneAnswer),
}

/// A write's answer (E-1.6).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "OnlineModelStaged")]
pub(crate) struct StagedAnswer {
    /// Each staged file written.
    staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    revision: String,
    /// The entry as staged.
    model: Item,
}

/// What a removal removed (E-1.9).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "OnlineModelRemoved")]
pub(crate) struct Removed {
    /// The entry's name, as it was written.
    model: String,
    /// The aliases that pointed at it, removed.
    aliases: Vec<String>,
}

/// A removal's answer (E-1.9).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "OnlineModelRemovedStaged")]
pub(crate) struct RemovedAnswer {
    /// Each staged file written.
    staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    revision: String,
    /// The entry and the aliases removed.
    removed: Removed,
}

/// A write's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "OnlineModelWriteResult")]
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
#[schemars(rename = "OnlineModelRemoveResult")]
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

/// `GET /admin/models`, with or without `?name=` (E-1.9).
fn get(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let asked = name_in_query(request.uri().query().unwrap_or_default());
        drop(request);
        let read = match asked {
            Err(error) => return error.into_response(),
            Ok(None) => read_all(&gate, &MODEL).await.map(|(revision, models)| {
                let answer = ReadAnswer::List(ListAnswer {
                    revision: revision.clone(),
                    models,
                });
                (revision, answer)
            }),
            Ok(Some(name)) => {
                read_named(&gate, &MODEL, name)
                    .await
                    .map(|(revision, model, running)| {
                        let answer = ReadAnswer::One(OneAnswer {
                            revision: revision.clone(),
                            model,
                            running,
                        });
                        (revision, answer)
                    })
            }
        };
        match read {
            Ok((revision, answer)) => revision::with_etag(ok(&answer), &revision),
            Err(response) => *response,
        }
    })
}

/// `POST /admin/models` (E-1.9).
fn post(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_model(gate, request, How::Add))
}

/// `PUT /admin/models?name=` (E-1.9).
fn put(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_model(gate, request, How::Replace))
}

/// `PATCH /admin/models?name=` (E-1.9).
fn patch(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_model(gate, request, How::Patch))
}

/// `DELETE /admin/models?name=` (E-1.9).
fn delete(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_model(gate, request, How::Remove))
}

/// An online model write, answered 201 for an entry added, 200 otherwise.
async fn write_model(gate: Arc<Gate>, request: Request, how: How) -> Response {
    match write(&gate, request, &MODEL, how).await {
        Ok(Wrote::Staged {
            staged,
            revision,
            item,
        }) => {
            let answer = StagedAnswer {
                staged,
                revision,
                model: item,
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
                model: name,
                aliases: also,
            },
        }),
        Ok(Wrote::DryRun(run)) => ok(&run),
        Err(response) => *response,
    }
}

#[cfg(test)]
#[path = "online_models-tests.rs"]
mod tests;
