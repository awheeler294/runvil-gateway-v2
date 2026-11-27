//! One connection's routes (E-1.10): `GET` and `PATCH
//! /admin/endpoints/{id}`. This computer only, with the key or the
//! sign-in cookie (S-3.4, S-3.6); the cross-site check covers them
//! (S-3.18). The read runs under the edit lock within its time limit; the
//! patch stages as every resource route does
//! ([`crate::settings::stage::routes::write`]: the revision, the dry run,
//! every check of `PUT /admin/config`), a refusal pointing into the patch
//! (E-1.5). The changes themselves are [`super::change`]; the routes are
//! signed up in [`routes`].

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::change::{Detail, Item, change, detail, headers, pending_of};
use super::keys;
use super::remove::not_found;
use super::routes::{dry_answer, id_of, on_disk, read_error};
use super::views::{in_effect, var};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::registry::Credential;
use crate::http::registry::operation::secret;
use crate::settings::resources::named::Pending;
use crate::settings::resources::{asked, body_of, current, object_body};
use crate::settings::revision;
use crate::settings::stage::dry_run::DryRunAnswer;
use crate::settings::stage::review::{self, by::By};
use crate::settings::stage::routes::write::{Done, Outcome, staging_write};
use crate::settings::stage::routes::{late, not_set_up, ok, pending_error, server_error, texts};
use crate::settings::view::{Staging, View, config};

mod routes;

/// How long the read may take, waiting for an edit included.
const DISK_WAIT: Duration = Duration::from_secs(10);

/// `PATCH /admin/endpoints/{id}`'s body (E-1.10), for the OpenAPI document
/// only: the route reads the body itself.
#[derive(Deserialize, JsonSchema)]
#[schemars(rename = "EndpointPatch")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the route reads the body itself"
)]
pub(crate) struct PatchBody {
    /// The connection's own id, if sent: it cannot change.
    id: Option<String>,
    /// `openai`, `anthropic` or `gemini`.
    protocol: Option<String>,
    /// The connection's address; a new one clears the saved key.
    base_url: Option<String>,
    /// A new key, saved encrypted; `"***"` keeps the current one; null
    /// removes it. Left out, like every field of a merge patch.
    #[serde(default)]
    #[schemars(schema_with = "secret")]
    api_key: Option<String>,
    /// Headers to add, change (text, or `"***"` to keep) or remove (null).
    headers: Option<Map<String, Value>>,
    /// Accepted and kept, with no effect.
    #[serde(default)]
    #[schemars(schema_with = "crate::settings::view::entries::any_json")]
    dominion: Option<Value>,
}

/// `GET /admin/endpoints/{id}`'s answer (E-1.10).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "EndpointOne")]
pub(crate) struct OneAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    revision: String,
    /// The connection as it will be once applied.
    endpoint: Item,
    /// The connection as in effect now; null when it does not run.
    running: Option<Detail>,
}

/// A patch's answer (E-1.6).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "EndpointPatched")]
pub(crate) struct PatchAnswer {
    /// Each staged file written.
    staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    revision: String,
    /// The connection as staged.
    endpoint: Item,
}

/// A patch's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "EndpointPatchResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the route answers each kind itself"
)]
pub(crate) enum PatchResult {
    /// Staged.
    Staged(PatchAnswer),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}

/// The revision, and the connection `id` as it will be (with how it runs),
/// when either has it; why, when a file cannot be read.
type Read = Result<(String, Option<(Item, Option<Detail>)>), String>;

/// The connection `id` read now, with the profile `running_profile`
/// running: as it will be once applied (the staged edit, else the file,
/// its key as it will read), and as it runs.
fn read(view: &View, staging: &Staging, running_profile: Option<&str>, id: &str) -> Read {
    let revision = view.revision();
    let now = current(view.settings_file(), &staging.store)?;
    let rows = review::rows_now(view, staging, running_profile)?;
    let live = staging.live.get();
    let running = in_effect(&live)
        .into_iter()
        .find(|endpoint| endpoint.id == id)
        .map(|endpoint| {
            let written = config::object(live.written.table(), &|text| text.to_owned());
            Detail {
                view: endpoint,
                headers: headers(&written, id),
            }
        });
    let listed = now
        .get("endpoint")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items
                .iter()
                .any(|item| item.get("id").and_then(Value::as_str) == Some(id))
        });
    let item = if listed {
        let key = keys::staged(view.settings_file(), &staging.store, id, &var)?;
        let staged = detail(&now, id, key);
        let pending = pending_of(id, &staged, running.as_ref(), &rows);
        Some(Item {
            detail: staged,
            pending,
        })
    } else {
        running.clone().map(|detail| Item {
            detail,
            pending: Some(Pending::Removed),
        })
    };
    Ok((revision, item.map(|item| (item, running))))
}

/// `GET /admin/endpoints/{id}` (E-1.10).
fn get_one(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let id = match id_of(&request) {
            Ok(id) => id,
            Err(error) => return error.into_response(),
        };
        drop(request);
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return not_set_up();
        };
        let running_profile = gate.profiles.running().map(str::to_owned);
        let work = {
            let (view, id) = (Arc::clone(&view), id.clone());
            move || {
                view.notice_hand_edits();
                read(&view, &staging, running_profile.as_deref(), &id)
            }
        };
        match view.edits().run(DISK_WAIT, work).await {
            Ok(Ok((revision, Some((endpoint, running))))) => {
                let answer = ok(&OneAnswer {
                    revision: revision.clone(),
                    endpoint,
                    running,
                });
                revision::with_etag(answer, &revision)
            }
            Ok(Ok((_, None))) => not_found(&id).into_response(),
            Ok(Err(reason)) => pending_error(&reason),
            Err(why) => late("reading the endpoint", &why),
        }
    })
}

/// `PATCH /admin/endpoints/{id}` (E-1.10).
fn patch_one(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let id = match id_of(&request) {
            Ok(id) => id,
            Err(error) => return error.into_response(),
        };
        let (parts, body) = request.into_parts();
        let caller = By::of(parts.extensions.get::<Credential>());
        let asked = match asked(&parts) {
            Ok(asked) => asked,
            Err(error) => return error.structured().into_response(),
        };
        let sent = match read_json(&parts, body).await {
            Ok(bytes) => object_body(&bytes, "the connection's keys to change"),
            Err(error) => Err(error),
        };
        let sent = match sent {
            Ok(sent) => sent,
            Err(error) => return error.structured().into_response(),
        };
        let found: Arc<OnceLock<usize>> = Arc::new(OnceLock::new());
        let make = {
            let (found, id) = (Arc::clone(&found), id.clone());
            move |view: &View, staging: &Staging| {
                let mut doc = current(view.settings_file(), &staging.store)
                    .map_err(|why| read_error(&why))?;
                let disk = on_disk(view, staging)?;
                let _ = found.set(change(&mut doc, &id, &sent, &disk)?);
                Ok(body_of(&doc))
            }
        };
        let after = {
            let id = id.clone();
            move |view: &View, staging: &Staging, running: Option<&str>| {
                read(view, staging, running, &id)
            }
        };
        match staging_write(&gate, (asked, caller), make, after).await {
            Ok(Done {
                outcome: Outcome::Staged(staged, _),
                revision,
                after: Some(Ok((_, Some((endpoint, _))))),
            }) => {
                tracing::info!("staged a change to the connection {id}");
                ok(&PatchAnswer {
                    staged: texts(staged),
                    revision,
                    endpoint,
                })
            }
            Ok(Done {
                outcome: Outcome::Staged(..),
                after: Some(Err(reason)),
                ..
            }) => pending_error(&reason),
            Ok(Done {
                outcome: Outcome::DryRun(run),
                revision,
                ..
            }) => dry_answer(run, revision),
            Ok(Done { .. }) => server_error(
                "config_write_error",
                "an endpoint change staged without its answer",
                "the edit was staged; read the endpoint again",
            ),
            Err(failed) => {
                // `\0` starts no pointer: a problem found before the
                // connection was is about the request as a whole.
                let from = found
                    .get()
                    .map_or_else(|| "\0".to_owned(), |at| format!("/config/endpoint/{at}"));
                failed.repointed(&from).into_response()
            }
        }
    })
}
