//! The endpoint routes (S-16.26 to S-16.28): `GET /admin/endpoints`,
//! `POST` and `DELETE /admin/endpoints/{id}`. This computer only, with the
//! key or the sign-in cookie (S-3.4, S-3.6); the cross-site check covers
//! the writes (S-3.18). The list reads the connections in effect under
//! the edit lock; the writes stage as every resource route does
//! ([`crate::settings::stage::routes::write`]: the revision, the dry run,
//! every check of `PUT /admin/config`), a refusal pointing into the body
//! (E-1.5). Nothing takes effect until the apply (S-2.9).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use serde_json::{Map, Value};

use super::views::{
    ConnectAnswer, ConnectBody, ConnectResult, DisconnectAnswer, DisconnectResult, ListAnswer,
    RemovedView, in_effect, staged_view, var,
};
use super::{BUILT_IN, Connected, Given, KeyNow, Removed, connect, connect_body, disconnect, keys};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType};
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, Parameter, RequestBody, Tag, piece, schema,
};
use crate::http::registry::{Access, Params, ROUTES, Route, Scope};
use crate::settings::resources::named::staging_words;
use crate::settings::resources::{asked, body_of, current, object_body};
use crate::settings::revision;
use crate::settings::stage::dry_run::{self, DryRunAnswer};
use crate::settings::stage::review::by::By;
use crate::settings::stage::routes::write::{Done, Outcome, staging_write};
use crate::settings::stage::routes::{late, not_set_up, ok, pending_error, server_error, texts};
use crate::settings::view::{Staging, View, config};

/// The words for one connection's path (E-2.2), also used by `one`'s routes.
pub(super) const ID_PATH: &[Parameter] = &[piece(
    "id",
    "The provider connection's `id`, as list_endpoints gives it.",
    "openai",
)];

/// How long the list may take, waiting for an edit included.
const DISK_WAIT: Duration = Duration::from_secs(10);

/// What the writes stage: connections take effect at the apply (S-2.9).
const WRITE_MARKS: Marks = Marks {
    applies: Applies::Staged,
    restart: false,
    destructive: false,
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static LIST: Route = Route {
    method: "GET",
    pattern: "/admin/endpoints",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: list,
    lists_problems: true,
    doc: Operation {
        id: "list_endpoints",
        description: "Lists the online provider connections in effect ([[endpoint]]), by id, each with its protocol, address, the online models it serves and its key only as status (set, missing or reenter) and hint, never the key itself. \
            supported is the built-in list of providers that connect_endpoint can connect with only a key. \
            It also gives the settings' revision (also in ETag), which a write sends back, and changes nothing.",
        tag: Tag::Online,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The connections in effect.",
            content: Content::Json {
                schema: schema::<ListAnswer>,
                example: include_str!("../../examples/list_endpoints.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static CONNECT: Route = Route {
    method: "POST",
    pattern: "/admin/endpoints/{id}",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: post,
    lists_problems: true,
    doc: Operation {
        id: "connect_endpoint",
        description: concat!(
            "Stages a provider connection, or new models on one, on top of the staged edit when there is one; the address is base_url when sent, else the connection's own, else the built-in list's (list_endpoints' supported); addresses on this computer or the home network can only be written in gateway.toml by hand. \
             api_key is a new key, saved encrypted; without one the current key is kept, except when the address changes, which clears it. \
             Each model is named <id>/<upstream> and served by this connection; its missing keys come from the cloud model sheet, and it needs a context from the item or the sheet. ",
            staging_words!()
        ),
        tag: Tag::Online,
        marks: WRITE_MARKS,
        path: ID_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<ConnectBody>,
            example: include_str!("../../examples/connect_endpoint-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The connection as it will be once applied, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<ConnectResult>,
                example: include_str!("../../examples/connect_endpoint.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static DISCONNECT: Route = Route {
    method: "DELETE",
    pattern: "/admin/endpoints/{id}",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: delete,
    lists_problems: true,
    doc: Operation {
        id: "disconnect_endpoint",
        description: concat!(
            "Stages the removal of a provider connection, on top of the staged edit when there is one: its entry and saved key, every online model only it serves (a model that names other connections keeps them) and every alias naming a removed model. \
             No such connection is 404 endpoint_not_found. ",
            staging_words!()
        ),
        tag: Tag::Online,
        marks: WRITE_MARKS,
        path: ID_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "What the removal staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<DisconnectResult>,
                example: include_str!("../../examples/disconnect_endpoint.json"),
            },
        }],
    },
};

/// `GET /admin/endpoints` (S-16.26).
fn list(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return not_set_up();
        };
        let work = {
            let view = Arc::clone(&view);
            move || {
                view.notice_hand_edits();
                let revision = view.revision();
                let endpoints = in_effect(&staging.live.get());
                ListAnswer {
                    revision,
                    supported: BUILT_IN
                        .iter()
                        .map(|(id, protocol, _)| ((*id).to_owned(), (*protocol).to_owned()))
                        .collect(),
                    endpoints,
                }
            }
        };
        match view.edits().run(DISK_WAIT, work).await {
            Ok(answer) => {
                let tag = answer.revision.clone();
                revision::with_etag(ok(&answer), &tag)
            }
            Err(why) => late("reading the endpoints", &why),
        }
    })
}

/// The `{id}` of the path, decoded.
pub(super) fn id_of(request: &Request) -> Result<String, ApiError> {
    let raw = request
        .extensions()
        .get::<Params>()
        .and_then(|params| params.get("id"))
        .unwrap_or_default();
    crate::auth::decode(&raw.replace('+', "%2B"))
        .ok_or_else(|| ApiError::malformed("the id in the path is not valid text").structured())
}

/// Why the settings cannot be read for a write (logged; never a value).
pub(super) fn read_error(reason: &str) -> ApiError {
    tracing::error!("the settings cannot be read for an endpoint write: {reason}");
    ApiError::new(
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "config_read_error",
        "the settings file cannot be read; the Gateway's log says why",
    )
}

/// The file on disk as `GET /admin/config` shows it.
pub(super) fn on_disk(view: &View, staging: &Staging) -> Result<Map<String, Value>, ApiError> {
    let saved: Vec<String> = staging
        .store
        .raw()
        .unwrap_or_default()
        .iter()
        .map(|raw| raw.setting().to_owned())
        .collect();
    config::read(view.settings_file(), &saved).map_err(|why| read_error(&why))
}

/// A staged refusal's pointer moved into the connect's body (E-1.5): the
/// connection's address and key to `/base_url` and `/api_key`, a new model
/// to its item; anything else is about the request as a whole.
fn moved(pointer: &str, connected: Option<&Connected>) -> String {
    let Some(connected) = connected else {
        return String::new();
    };
    let endpoint = format!("/config/endpoint/{}/", connected.endpoint);
    if let Some(key) = pointer.strip_prefix(&endpoint)
        && matches!(key, "base_url" | "api_key")
    {
        return format!("/{key}");
    }
    connected
        .models
        .iter()
        .find(|(at, _)| {
            let place = format!("/config/model/{at}");
            pointer == place || pointer.starts_with(&format!("{place}/"))
        })
        .map_or_else(String::new, |(_, index)| format!("/models/{index}"))
}

/// `POST /admin/endpoints/{id}` (S-16.27).
fn post(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let id = match id_of(&request).and_then(|id| super::check_id(&id).map(|()| id)) {
            Ok(id) => id,
            Err(error) => return error.structured().into_response(),
        };
        let (parts, body) = request.into_parts();
        let caller = By::of(&parts.extensions);
        let keys_allowed = caller.may_send_keys();
        let asked = match asked(&parts) {
            Ok(asked) => asked,
            Err(error) => return error.structured().into_response(),
        };
        let sent = match read_json(&parts, body).await {
            Ok(bytes) => object_body(&bytes, "api_key, base_url and models"),
            Err(error) => Err(error),
        };
        let sent = match sent.and_then(|sent| connect_body(&sent)) {
            Ok(sent) => sent,
            Err(error) => return error.structured().into_response(),
        };
        let sheet = gate.sheets.in_use().ok();
        let found: Arc<OnceLock<Connected>> = Arc::new(OnceLock::new());
        let make = {
            let (found, id) = (Arc::clone(&found), id.clone());
            move |view: &View, staging: &Staging| {
                let mut doc = current(view.settings_file(), &staging.store)
                    .map_err(|why| read_error(&why))?;
                let disk = on_disk(view, staging)?;
                let (status, _) = keys::staged(view.settings_file(), &staging.store, &id, &var)
                    .map_err(|why| read_error(&why))?;
                let given = Given {
                    id: &id,
                    disk: &disk,
                    key: KeyNow::from(status),
                    sheet: sheet.as_deref().map(|in_use| &in_use.sheet),
                    keys_allowed,
                };
                let _ = found.set(connect(&mut doc, sent, &given)?);
                Ok(body_of(&doc))
            }
        };
        let after = {
            let id = id.clone();
            move |view: &View, staging: &Staging, _: Option<&str>| {
                let doc = current(view.settings_file(), &staging.store)?;
                let key = keys::staged(view.settings_file(), &staging.store, &id, &var)?;
                Ok::<_, String>(staged_view(&doc, &id, key))
            }
        };
        match staging_write(&gate, (asked, caller), make, after).await {
            Ok(Done {
                outcome: Outcome::Staged(staged, _),
                revision,
                after: Some(Ok(endpoint)),
            }) => {
                tracing::info!("staged the connection {id}");
                ok(&ConnectAnswer {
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
                "an endpoint write staged without its answer",
                "the edit was staged; read the endpoints again",
            ),
            Err(failed) => failed
                .repointed_by(&|pointer| moved(pointer, found.get()))
                .into_response(),
        }
    })
}

/// A dry run's answer (E-1.4).
pub(super) fn dry_answer(run: dry_run::DryRun, revision: String) -> Response {
    ok(&DryRunAnswer {
        dry_run: true,
        revision,
        changes: run.changes,
        restart_required: run.restart_required,
        imported: None,
    })
}

/// `DELETE /admin/endpoints/{id}` (S-16.28).
fn delete(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let id = match id_of(&request) {
            Ok(id) => id,
            Err(error) => return error.into_response(),
        };
        let (parts, _) = request.into_parts();
        let caller = By::of(&parts.extensions);
        let asked = match asked(&parts) {
            Ok(asked) => asked,
            Err(error) => return error.structured().into_response(),
        };
        let found: Arc<OnceLock<Removed>> = Arc::new(OnceLock::new());
        let make = {
            let (found, id) = (Arc::clone(&found), id.clone());
            move |view: &View, staging: &Staging| {
                let mut doc = current(view.settings_file(), &staging.store)
                    .map_err(|why| read_error(&why))?;
                let _ = found.set(disconnect(&mut doc, &id)?);
                Ok(body_of(&doc))
            }
        };
        let after = |_: &View, _: &Staging, _: Option<&str>| ();
        match staging_write(&gate, (asked, caller), make, after).await {
            Ok(Done {
                outcome: Outcome::Staged(staged, _),
                revision,
                ..
            }) => {
                tracing::info!("staged the removal of the connection {id}");
                let removed = found.get().cloned().unwrap_or_default();
                ok(&DisconnectAnswer {
                    staged: texts(staged),
                    revision,
                    removed: RemovedView {
                        endpoint: removed.endpoint,
                        models: removed.models,
                        aliases: removed.aliases,
                    },
                })
            }
            Ok(Done {
                outcome: Outcome::DryRun(run),
                revision,
                ..
            }) => dry_answer(run, revision),
            Err(failed) => failed.repointed_by(&|_| String::new()).into_response(),
        }
    })
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
