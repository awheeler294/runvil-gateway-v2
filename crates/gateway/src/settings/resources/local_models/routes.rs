//! The local model entry routes (E-1.8): `GET` and `POST
//! /admin/local-models`, and `GET`, `PUT`, `PATCH` and `DELETE
//! /admin/local-models?name=`. This computer only, with the key or the
//! sign-in cookie (S-3.4); the cross-site check covers the writes (S-3.18)
//! and a body is read as every route reads one (415, 413, 408). A read
//! runs under the edit lock within its time limit, a write as every
//! staging write does ([`crate::settings::stage::routes::write`]): whether
//! the entry exists (409, 404) is decided under the same lock, on the
//! settings as they are then. The answers are [`answers`], the writes
//! [`mod@write`].

use std::sync::Arc;
use std::time::Duration;

use axum::extract::Request;
use axum::http::request::Parts;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use serde_json::Map;
use serde_json::Value;

use super::{listing, not_found, one};
use crate::http::Gate;
use crate::http::error::ApiError;
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, Parameter, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::settings::resources::current;
use crate::settings::revision;
use crate::settings::stage::dry_run::{self, DryRunAnswer};
use crate::settings::stage::review::{self, rows::Change};
use crate::settings::stage::routes::{late, ok, pending_error};
use crate::settings::view::{Staging, View, config};

mod answers;
mod write;

use answers::{
    EntryValues, ListAnswer, OneAnswer, ReadAnswer, RemoveResult, StagedAnswer, WriteResult,
};

/// How long a read may take, waiting for an edit included.
const DISK_WAIT: Duration = Duration::from_secs(10);

/// The routes' path.
const PATH: &str = "/admin/local-models";

/// What the writes stage: they change the settings, and a model's `env`
/// takes effect only at the next start.
const WRITE_MARKS: Marks = Marks {
    applies: Applies::Staged,
    restart: true,
    destructive: false,
};

/// `?name=` on a read (E-1.8).
const NAME_READ: Parameter = Parameter {
    name: "name",
    description: "One entry's name, exactly as written, to read only it (with how it runs now); left out, every entry is listed.",
    required: false,
    schema: schema::<String>,
    example: "qwen3-4b",
};

/// `?name=` on a write to one entry (E-1.8).
const NAME_WRITE: Parameter = Parameter {
    name: "name",
    description: "The entry's name, exactly as written.",
    required: true,
    schema: schema::<String>,
    example: "qwen3-4b",
};

/// The OpenAPI document's description of a staging write's revision and
/// dry run, shared by the writes.
macro_rules! staging_words {
    () => {
        "Every check of stage_config is made and a refusal stages nothing; nothing takes effect until apply_staged_config. \
         Send the revision you read (?revision= or If-Match); with ?dry_run=true it stages nothing and answers the changes the review would then show."
    };
}

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static GET: Route = Route {
    method: "GET",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: get_models,
    lists_problems: true,
    doc: Operation {
        id: "list_local_models",
        description: "Lists the local model entries ([[local_model]]) in file order, each as it will be once the staged edit is applied (env values as \"***\"), with pending: added, changed or removed against what runs now, or null. \
            An entry the staged edit removes is listed last, as removed. Models found on disk without an entry are listed by list_library, not here. \
            With ?name=, answers that one entry and running, the entry as in effect now (null when it does not run); no such entry is 404 local_model_not_found. \
            It also gives the settings' revision (also in ETag), which a write sends back, and changes nothing.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: &[],
        query: &[NAME_READ],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The entries, or the one named.",
            content: Content::Json {
                schema: schema::<ReadAnswer>,
                example: include_str!("../../examples/list_local_models.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static POST: Route = Route {
    method: "POST",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: self::write::post_model,
    lists_problems: true,
    doc: Operation {
        id: "add_local_model",
        description: concat!(
            "Stages a new local model entry, its name in the body (not ?name=), at the end of the list, on top of the staged edit when there is one. \
             A name any model entry already has is 409 local_model_exists. \
             For a model found on disk without an entry (named exactly as list_library names it) the entry also gets context 32768 and cache_type_k and cache_type_v q8_0 unless sent, and its source (org/repo:QUANT or its file) when none is sent. ",
            staging_words!()
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: &[],
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<EntryValues>,
            example: include_str!("../../examples/add_local_model-request.json"),
        }),
        answers: &[
            Answer {
                status: 201,
                description: "The entry is staged.",
                content: Content::Json {
                    schema: schema::<StagedAnswer>,
                    example: include_str!("../../examples/add_local_model.json"),
                },
            },
            Answer {
                status: 200,
                description: "A dry run: nothing is staged; what the review would then show.",
                content: Content::Json {
                    schema: schema::<DryRunAnswer>,
                    example: include_str!("../../examples/add_local_model-dry_run.json"),
                },
            },
        ],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PUT: Route = Route {
    method: "PUT",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: self::write::put_model,
    lists_problems: true,
    doc: Operation {
        id: "replace_local_model",
        description: concat!(
            "Stages the local model entry ?name= names replaced whole, on top of the staged edit when there is one: a key left out returns to its default, except env, which only a hand edit changes and is kept. \
             A name in the body must be the entry's own (400 otherwise: entries are not renamed); no such entry is 404 local_model_not_found. ",
            staging_words!(),
            " To change a few keys only, use update_local_model."
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: &[],
        query: &[NAME_WRITE, revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<EntryValues>,
            example: include_str!("../../examples/replace_local_model-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The entry as staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<WriteResult>,
                example: include_str!("../../examples/replace_local_model.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PATCH: Route = Route {
    method: "PATCH",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: self::write::patch_model,
    lists_problems: true,
    doc: Operation {
        id: "update_local_model",
        description: concat!(
            "Stages a change to some keys of the local model entry ?name= names, on top of the staged edit when there is one, as a JSON merge patch: a key left out is unchanged, one set to null returns to its default. \
             A name in the patch must be the entry's own (400 otherwise); no such entry is 404 local_model_not_found; env only a hand edit changes. ",
            staging_words!()
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: &[],
        query: &[NAME_WRITE, revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<EntryValues>,
            example: include_str!("../../examples/update_local_model-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The entry as staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<WriteResult>,
                example: include_str!("../../examples/update_local_model.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static DELETE: Route = Route {
    method: "DELETE",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: self::write::delete_model,
    lists_problems: true,
    doc: Operation {
        id: "remove_local_model",
        description: concat!(
            "Stages the removal of the local model entry ?name= names, on top of the staged edit when there is one, with its name from every profile's models and every alias pointing at it; anything else left broken is refused. \
             It never deletes the model's files; a loaded model is unloaded at the apply once it answers nothing. No such entry is 404 local_model_not_found. ",
            staging_words!()
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: &[],
        query: &[NAME_WRITE, revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "What is staged as removed, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<RemoveResult>,
                example: include_str!("../../examples/remove_local_model.json"),
            },
        }],
    },
};

/// The settings as they read now: the revision first, then the content
/// (E-1.2).
pub(super) struct Now {
    /// The revision (E-1.1).
    pub(super) revision: String,
    /// The settings as they will be (the staged edit, else the file).
    pub(super) current: Map<String, Value>,
    /// The settings file running.
    pub(super) running: Map<String, Value>,
    /// The rows from what runs to `current`.
    pub(super) rows: Vec<Change>,
}

/// The settings as they read now, with the profile `running_profile`
/// running; why, when a file cannot be read.
pub(super) fn now(
    view: &View,
    staging: &Staging,
    running_profile: Option<&str>,
) -> Result<Now, String> {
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

/// The `?name=` of `parts`: `None` when there is none.
///
/// # Errors
///
/// 400 `malformed_request` when it is not UTF-8 once decoded.
pub(super) fn name_asked(parts: &Parts) -> Result<Option<String>, ApiError> {
    name_in_query(parts.uri.query().unwrap_or_default())
}

/// The `?name=` of the query `query`: `None` when there is none.
///
/// # Errors
///
/// 400 `malformed_request` when it is not UTF-8 once decoded.
pub(crate) fn name_in_query(query: &str) -> Result<Option<String>, ApiError> {
    let given = query.split('&').any(|field| {
        let key = field.split_once('=').map_or(field, |(key, _)| key);
        crate::auth::decode(key).as_deref() == Some("name")
    });
    match crate::auth::query_value(query, "name") {
        Some(name) => Ok(Some(name)),
        None if given => Err(ApiError::malformed("name is not valid text").structured()),
        None => Ok(None),
    }
}

/// `GET /admin/local-models`, with or without `?name=` (E-1.8).
fn get_models(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let (parts, _) = request.into_parts();
        let name = match name_asked(&parts) {
            Ok(name) => name,
            Err(error) => return error.into_response(),
        };
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return crate::settings::stage::routes::not_set_up();
        };
        let running_profile = gate.profiles.running().map(str::to_owned);
        let work = {
            let view = Arc::clone(&view);
            move || {
                view.notice_hand_edits();
                now(&view, &staging, running_profile.as_deref())
            }
        };
        let read = match view.edits().run(DISK_WAIT, work).await {
            Ok(Ok(read)) => read,
            Ok(Err(reason)) => return pending_error(&reason),
            Err(why) => return late("reading the local model entries", &why),
        };
        let tag = read.revision.clone();
        let answer = match name {
            None => ok(&ReadAnswer::List(ListAnswer {
                revision: read.revision,
                local_models: listing(&read.current, &read.running, &read.rows),
            })),
            Some(name) => match one(&read.current, &read.running, &read.rows, &name) {
                Some((local_model, running)) => ok(&ReadAnswer::One(OneAnswer {
                    revision: read.revision,
                    local_model,
                    running,
                })),
                None => return not_found(&name).into_response(),
            },
        };
        revision::with_etag(answer, &tag)
    })
}
