//! The settings section routes (E-1.7): `GET`, `PUT` and `PATCH
//! /admin/settings/{section}`. This computer only, with the key or the
//! sign-in cookie (S-3.4); the cross-site check covers the writes (S-3.18)
//! and the body is read as every route reads one (415, 413, 408). A read
//! runs under the edit lock within its time limit, a write as every
//! staging write does ([`crate::settings::stage::routes::write`]). An
//! unknown section is 404 `settings_section_not_found` before anything
//! else.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::sections::{self, SectionEntry};
use super::{asked, body_of, current, object_body};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::ApiError;
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, Parameter, RequestBody, Tag, piece, schema,
};
use crate::http::registry::{Access, Params, ROUTES, Route, Scope};
use crate::settings::revision;
use crate::settings::stage::dry_run::{self, DryRunAnswer};
use crate::settings::stage::review::{self, by::By};
use crate::settings::stage::routes::write::{Done, Outcome, staging_write};
use crate::settings::stage::routes::{late, ok, pending_error, server_error, texts};
use crate::settings::view::{Staging, View};

/// The words for one section's path (E-2.2).
const SECTION_PATH: &[Parameter] = &[piece(
    "section",
    "One of: server, timeouts, local, downloads, hf, ui, stt or tools.web_search.",
    "server",
)];

/// How long a read may take, waiting for an edit included.
const DISK_WAIT: Duration = Duration::from_secs(10);

/// What the section's writes stage: they change the settings, so a
/// restart may be needed for some.
const WRITE_MARKS: Marks = Marks {
    applies: Applies::Staged,
    restart: true,
    destructive: false,
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static GET: Route = Route {
    method: "GET",
    pattern: "/admin/settings/{section}",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: get_section,
    lists_problems: true,
    doc: Operation {
        id: "get_settings_section",
        description: "Reads one settings section: server, timeouts, local, downloads, hf, ui, stt or tools.web_search. \
            Each setting comes as get_config gives it (its value in effect, default, source, when a change takes effect and whether it can be changed; a key only as status and hint), with staged, the staged value, when a staged edit changes it. \
            It also gives the settings' revision (also in ETag), which a write sends back. It changes nothing; an unknown section is 404 settings_section_not_found.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: SECTION_PATH,
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The section's settings.",
            content: Content::Json {
                schema: schema::<SectionAnswer>,
                example: include_str!("../examples/get_settings_section.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PUT: Route = Route {
    method: "PUT",
    pattern: "/admin/settings/{section}",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: put_section,
    lists_problems: true,
    doc: Operation {
        id: "replace_settings_section",
        description: "Stages one settings section replaced whole, on top of the staged edit when there is one: a setting left out returns to its default, except those only a hand edit may change, which keep their value. \
            A key sent as \"***\" keeps the current one, other text is a new key saved encrypted, and null or leaving it out removes it; text holding a ${...} reference, anywhere in it, may only be sent back unchanged where it already is (one can only be added by editing gateway.toml). \
            Every check of stage_config is made and a refusal stages nothing; nothing takes effect until apply_staged_config. \
            Send the revision you read (?revision= or If-Match); with ?dry_run=true it stages nothing and answers the changes the review would then show. To change a few settings only, use update_settings_section.",
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: SECTION_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<SectionValues>,
            example: include_str!("../examples/replace_settings_section-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The section as staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<SectionResult>,
                example: include_str!("../examples/replace_settings_section.json"),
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
    pattern: "/admin/settings/{section}",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: patch_section,
    lists_problems: true,
    doc: Operation {
        id: "update_settings_section",
        description: "Stages a change to some settings of one section, on top of the staged edit when there is one, as a JSON merge patch: a setting left out is unchanged, one set to null returns to its default. \
            A key sent as \"***\" is kept, other text is a new key saved encrypted, null removes it; text holding a ${...} reference, anywhere in it, may only be sent back unchanged where it already is (one can only be added by editing gateway.toml), and settings only a hand edit may change are refused. \
            Every check of stage_config is made and a refusal stages nothing; nothing takes effect until apply_staged_config. \
            Send the revision you read (?revision= or If-Match); with ?dry_run=true it stages nothing and answers the changes the review would then show.",
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: SECTION_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<SectionValues>,
            example: include_str!("../examples/update_settings_section-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The section as staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<SectionResult>,
                example: include_str!("../examples/update_settings_section.json"),
            },
        }],
    },
};

/// A section's settings sent to `PUT` or `PATCH` (E-1.7), for the OpenAPI
/// document only: the routes read the body themselves.
#[derive(Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(
    rename = "SettingsSectionValues",
    description = "The section's settings by key, as get_config's config has them under the section (a key as \"***\", a new key's text or null)."
)]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes read the body themselves"
)]
pub(crate) struct SectionValues(Map<String, Value>);

/// `GET /admin/settings/{section}`'s answer (E-1.7).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "SettingsSection")]
pub(crate) struct SectionAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    revision: String,
    /// The section.
    section: String,
    /// Each setting of the section, by its key.
    settings: BTreeMap<String, SectionEntry>,
}

/// A section write's answer (E-1.6, E-1.7): the staged files and the
/// section as it now reads.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SettingsSectionStaged")]
pub(crate) struct SectionStaged {
    /// Each staged file written.
    staged: Vec<String>,
    /// The section as it now reads, with the revision after the write.
    #[serde(flatten)]
    section: SectionAnswer,
}

/// A section write's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "SettingsSectionResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes answer each kind themselves"
)]
pub(crate) enum SectionResult {
    /// The section is staged.
    Staged(SectionStaged),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}

/// The section `request` names.
fn section_of(request: &Request) -> Result<&'static str, ApiError> {
    let name = request
        .extensions()
        .get::<Params>()
        .and_then(|params| params.get("section"))
        .unwrap_or_default();
    sections::known(name)
}

/// The section `section` as it reads now: the revision first, then the
/// content (E-1.2), each setting with the staged value from the review.
fn answer(
    view: &View,
    staging: &Staging,
    running_profile: Option<&str>,
    section: &str,
) -> Result<SectionAnswer, String> {
    let pending = review::pending_now(view, staging, running_profile, &|| {})?;
    let settings = view.report().settings(&|name| std::env::var_os(name));
    Ok(SectionAnswer {
        revision: pending.revision,
        section: section.to_owned(),
        settings: sections::entries(section, &settings, &pending.changes),
    })
}

/// `GET /admin/settings/{section}` (E-1.7).
fn get_section(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let section = match section_of(&request) {
            Ok(section) => section,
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
                answer(&view, &staging, running_profile.as_deref(), section)
            }
        };
        match view.edits().run(DISK_WAIT, work).await {
            Ok(Ok(found)) => {
                let tag = found.revision.clone();
                revision::with_etag(ok(&found), &tag)
            }
            Ok(Err(reason)) => pending_error(&reason),
            Err(why) => late("reading the settings section", &why),
        }
    })
}

/// How a write changes the section.
#[derive(Clone, Copy)]
enum How {
    /// `PUT`: replaced whole.
    Replace,
    /// `PATCH`: a merge patch.
    Patch,
}

/// `PUT /admin/settings/{section}` (E-1.7).
fn put_section(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_section(gate, request, How::Replace))
}

/// `PATCH /admin/settings/{section}` (E-1.7).
fn patch_section(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(write_section(gate, request, How::Patch))
}

/// A section write (E-1.6, E-1.7): the section, the revision and the body
/// checked first, then staged as every staging write is.
async fn write_section(gate: Arc<Gate>, request: Request, how: How) -> Response {
    let section = match section_of(&request) {
        Ok(section) => section,
        Err(error) => return error.into_response(),
    };
    let (parts, body) = request.into_parts();
    let caller = By::of(&parts.extensions);
    let asked = match asked(&parts) {
        Ok(asked) => asked,
        Err(error) => return error.structured().into_response(),
    };
    let sent = match read_json(&parts, body).await {
        Ok(bytes) => object_body(&bytes, "the section's settings"),
        Err(error) => Err(error),
    };
    let sent = match sent {
        Ok(sent) => sent,
        Err(error) => return error.structured().into_response(),
    };
    let make = move |view: &View, staging: &Staging| {
        let mut doc = current(view.settings_file(), &staging.store).map_err(|reason| {
            tracing::error!("the settings cannot be read for a section write: {reason}");
            ApiError::new(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                crate::http::error::ErrorType::Server,
                "config_read_error",
                "the settings file cannot be read; the Gateway's log says why",
            )
        })?;
        match how {
            How::Replace => sections::replace(&mut doc, section, sent),
            How::Patch => sections::patch(&mut doc, section, &Value::Object(sent)),
        }
        Ok(body_of(&doc))
    };
    let after = move |view: &View, staging: &Staging, running: Option<&str>| {
        answer(view, staging, running, section)
    };
    match staging_write(&gate, (asked, caller), make, after).await {
        Ok(Done {
            outcome: Outcome::Staged(staged, _),
            after: Some(Ok(section)),
            ..
        }) => {
            tracing::info!("staged a settings edit");
            ok(&SectionStaged {
                staged: texts(staged),
                section,
            })
        }
        Ok(Done {
            outcome: Outcome::Staged(..),
            after: Some(Err(reason)),
            ..
        }) => pending_error(&reason),
        Ok(Done {
            outcome: Outcome::Staged(..),
            after: None,
            ..
        }) => server_error(
            "config_write_error",
            "a section write staged without its answer",
            "the edit was staged; read the section again",
        ),
        Ok(Done {
            outcome: Outcome::DryRun(run),
            revision,
            ..
        }) => ok(&DryRunAnswer {
            dry_run: true,
            revision,
            changes: run.changes,
            restart_required: run.restart_required,
            imported: None,
        }),
        Err(failed) => failed
            .repointed(&sections::pointer(section))
            .into_response(),
    }
}
