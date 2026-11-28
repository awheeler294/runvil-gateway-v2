//! The secrets' routes (E-1.14): `GET /admin/secrets`, `PUT` and `DELETE
//! /admin/secrets/{name}`. This computer only, with the key or the
//! sign-in cookie (S-3.4); the cross-site check covers them (S-3.18) and
//! the body is read as every route reads one (415, 413, 408). The read
//! runs under the edit lock within its time limit; a write stages as
//! every resource route does ([`crate::settings::stage::routes::write`]:
//! the revision, the dry run, every check of `PUT /admin/config`, the
//! change log), a refusal pointing into the body (E-1.5).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use super::answers::{ListAnswer, SecretRequest, SecretResult, StagedAnswer};
use super::{
    Name, SecretView, Sent, Sides, listed, name_of, own_rejected, put_in, search_placed,
    search_unplaced, sent_of, will_be,
};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorItem, ErrorType};
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, Parameter, RequestBody, Tag, piece, schema,
};
use crate::http::registry::{Access, Params, ROUTES, Route, Scope};
use crate::settings::resources::endpoints::pointer;
use crate::settings::resources::named::staging_words;
use crate::settings::resources::{asked, body_of, current};
use crate::settings::revision;
use crate::settings::stage::dry_run::{self, Asked, DryRunAnswer};
use crate::settings::stage::refusals;
use crate::settings::stage::review::{self, by::By};
use crate::settings::stage::routes::write::{Done, Outcome, staging_write};
use crate::settings::stage::routes::{late, not_set_up, ok, pending_error, server_error, texts};
use crate::settings::view::secrets::STARS;
use crate::settings::view::{Staging, View, config};

/// The words for one secret's path (E-2.2).
const ONE_PATH: &[Parameter] = &[piece(
    "name",
    "The secret's name, as list_secrets gives it.",
    "endpoint.openai.api_key",
)];

/// How long the read may take, waiting for an edit included.
const DISK_WAIT: Duration = Duration::from_secs(10);

/// One secret's path.
const ONE: &str = "/admin/secrets/{name}";

/// What the writes stage: keys, used from the next request after the
/// apply.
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
static GET: Route = Route {
    method: "GET",
    pattern: "/admin/secrets",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: get_secrets,
    lists_problems: true,
    doc: Operation {
        id: "list_secrets",
        description: "Lists every secret setting with its state, never its value: server.api_key, endpoint.<id>.api_key for each connection, tools.web_search.api_key and hf.token. \
            Each shows status (set, missing or reenter) and hint as they will be once the staged edit is applied, variable (the environment variable a ${NAME} reference names, or null), used_by (the models or feature that use it), changeable, and pending (added, changed, removed or null). \
            It also gives the settings' revision (also in ETag), which a write sends back, and changes nothing.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Every secret.",
            content: Content::Json {
                schema: schema::<ListAnswer>,
                example: include_str!("../../examples/list_secrets.json"),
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
    pattern: ONE,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Admin,
    handler: put_secret,
    lists_problems: true,
    doc: Operation {
        id: "set_secret",
        description: concat!(
            "Stages a new key for one secret, on top of the staged edit when there is one: value is saved encrypted at the apply exactly as typed (a line break is refused; hf.token is trimmed of surrounding spaces and quotes), and \"***\" keeps the current key. \
             A variable is written as ${NAME} only where the settings already hold that same reference (a reference can only be added by editing gateway.toml). \
             server.api_key is refused with 422 config_write_rejected (so is tools.web_search.api_key while gateway.toml has no [tools.web_search] section), new hf.token text with 422 set_by_environment while HF_TOKEN decides it, and an unknown secret or connection is 404 secret_not_found. ",
            staging_words!()
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: ONE_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<SecretRequest>,
            example: include_str!("../../examples/set_secret-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The secret as it will be once applied, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<SecretResult>,
                example: include_str!("../../examples/set_secret.json"),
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
    pattern: ONE,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Admin,
    handler: delete_secret,
    lists_problems: true,
    doc: Operation {
        id: "remove_secret",
        description: concat!(
            "Stages the removal of one secret, the value written in gateway.toml and the key saved from the Settings page, on top of the staged edit when there is one; HF_TOKEN itself is never changed. \
             server.api_key is refused with 422 config_write_rejected, and an unknown secret or connection is 404 secret_not_found. ",
            staging_words!()
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: ONE_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The secret as it will be once applied, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<SecretResult>,
                example: include_str!("../../examples/remove_secret.json"),
            },
        }],
    },
};

/// The revision and every secret, read now; why, when a file cannot be
/// read.
type Read = Result<(String, Vec<SecretView>), String>;

/// Every secret read now, with the profile `running_profile` running:
/// the revision first, then the content.
fn read(view: &View, staging: &Staging, running_profile: Option<&str>) -> Read {
    let revision = view.revision();
    let rows = review::rows_now(view, staging, running_profile)?;
    let (table, saved) = will_be(view.settings_file(), &staging.store)?;
    let live = staging.live.get();
    let var = |name: &str| std::env::var(name).ok();
    let sides = Sides {
        staged: (&table, &saved),
        running: (live.written.table(), &live.saved),
        own_key: live.api_key.as_str(),
        hf_decided: hf_decided(view),
        var: &var,
    };
    Ok((revision, listed(&sides, &rows)))
}

/// Whether `HF_TOKEN` decides the token, judged by `gateway.toml` on disk
/// (S-2.2, S-17.8).
fn hf_decided(view: &View) -> bool {
    let var = |name: &str| std::env::var(name).ok();
    config::read_text(view.settings_file())
        .is_ok_and(|(_, disk)| refusals::token_set_by(&disk, &var))
}

/// The secret named in the path.
///
/// # Errors
///
/// 400 for a name that is not valid text; 404 `secret_not_found`.
fn name_param(request: &Request) -> Result<Name, ApiError> {
    let raw = request
        .extensions()
        .get::<Params>()
        .and_then(|params| params.get("name"))
        .unwrap_or_default();
    let text = crate::auth::decode(&raw.replace('+', "%2B")).ok_or_else(|| {
        ApiError::malformed("the name in the path is not valid text").structured()
    })?;
    name_of(&text)
}

/// `GET /admin/secrets` (E-1.14).
fn get_secrets(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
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
                read(&view, &staging, running_profile.as_deref())
            }
        };
        match view.edits().run(DISK_WAIT, work).await {
            Ok(Ok((revision, secrets))) => {
                let answer = ok(&ListAnswer {
                    revision: revision.clone(),
                    secrets,
                });
                revision::with_etag(answer, &revision)
            }
            Ok(Err(reason)) => pending_error(&reason),
            Err(why) => late("reading the secrets", &why),
        }
    })
}

/// `PUT /admin/secrets/{name}` (E-1.14).
fn put_secret(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let name = match name_param(&request) {
            Ok(Name::Own) => return own_rejected().into_response(),
            Ok(name) => name,
            Err(error) => return error.into_response(),
        };
        let (parts, body) = request.into_parts();
        let asked = match asked(&parts) {
            Ok(asked) => asked,
            Err(error) => return error.structured().into_response(),
        };
        let sent = match read_json(&parts, body).await {
            Ok(bytes) => sent_of(&bytes, &name),
            Err(error) => Err(error),
        };
        match sent {
            Ok(sent) => stage(&gate, &parts, asked, name, Some(sent)).await,
            Err(error) => error.structured().into_response(),
        }
    })
}

/// `DELETE /admin/secrets/{name}` (E-1.14).
fn delete_secret(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let name = match name_param(&request) {
            Ok(Name::Own) => return own_rejected().into_response(),
            Ok(name) => name,
            Err(error) => return error.into_response(),
        };
        let (parts, _) = request.into_parts();
        match asked(&parts) {
            Ok(asked) => stage(&gate, &parts, asked, name, None).await,
            Err(error) => error.structured().into_response(),
        }
    })
}

/// S-17.8's refusal of a `PUT` of the token while `HF_TOKEN` decides it,
/// pointing at `field`.
fn set_by_environment(field: &str) -> ApiError {
    let message = "The Hugging Face token is set by the environment variable HF_TOKEN.";
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorType::InvalidRequest,
        "set_by_environment",
        message,
    )
    .with_errors(vec![ErrorItem::new(
        field.to_owned(),
        message.to_owned(),
        None,
    )])
}

/// Why the settings cannot be read for a write (logged; never a value).
fn read_error(reason: &str) -> ApiError {
    tracing::error!("the settings cannot be read for a secret write: {reason}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "config_read_error",
        "the settings file cannot be read; the Gateway's log says why",
    )
}

/// Stages `sent` as the secret `name`, or its removal for `None`, on the
/// settings as they are now, as every staging write does. New token text
/// is refused while `HF_TOKEN` decides the token (S-2.7, S-17.8; `"***"`
/// keeps the saved one, a reference goes to the reference check), and any
/// `PUT` of the web search's key while the settings have no
/// `[tools.web_search]`.
async fn stage(
    gate: &Arc<Gate>,
    parts: &Parts,
    asked: Asked,
    name: Name,
    sent: Option<Sent>,
) -> Response {
    let caller = By::of(&parts.extensions);
    let field = sent
        .as_ref()
        .map_or_else(String::new, |sent| pointer(&[sent.field()]));
    let place: Arc<OnceLock<String>> = Arc::new(OnceLock::new());
    let make = {
        let (place, name, field) = (Arc::clone(&place), name.clone(), field.clone());
        move |view: &View, staging: &Staging| {
            let new_text = matches!(&sent, Some(Sent::Value(text)) if text != STARS);
            if name == Name::HfToken && new_text && hf_decided(view) {
                return Err(set_by_environment(&field));
            }
            let mut doc =
                current(view.settings_file(), &staging.store).map_err(|why| read_error(&why))?;
            if name == Name::WebSearch && sent.is_some() && !search_placed(&doc) {
                return Err(search_unplaced(&field));
            }
            let at = put_in(&mut doc, &name, sent.as_ref().map(Sent::written))?;
            let _ = place.set(at);
            Ok(body_of(&doc))
        }
    };
    let after =
        |view: &View, staging: &Staging, running: Option<&str>| read(view, staging, running);
    match staging_write(gate, (asked, caller), make, after).await {
        Ok(Done {
            outcome: Outcome::Staged(staged, _),
            revision,
            after: Some(Ok((_, list))),
        }) => match list.into_iter().find(|secret| secret.name == name.text()) {
            Some(secret) => {
                tracing::info!("staged a change to the secret {}", name.text());
                ok(&StagedAnswer {
                    staged: texts(staged),
                    revision,
                    secret,
                })
            }
            None => server_error(
                "config_write_error",
                "a secret change staged without its answer",
                "the edit was staged; read the secrets again",
            ),
        },
        Ok(Done {
            outcome: Outcome::Staged(..),
            after: Some(Err(reason)),
            ..
        }) => pending_error(&reason),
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
        Ok(Done { .. }) => server_error(
            "config_write_error",
            "a secret change staged without its answer",
            "the edit was staged; read the secrets again",
        ),
        Err(failed) => {
            let at = place.get().cloned();
            failed
                .repointed_by(&|pointer| {
                    if at.as_deref() == Some(pointer) {
                        field.clone()
                    } else {
                        String::new()
                    }
                })
                .into_response()
        }
    }
}
