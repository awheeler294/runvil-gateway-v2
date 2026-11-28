//! The routes of the Hugging Face token (S-17.8): `GET`, `PUT` and
//! `DELETE /admin/hf/token`, this computer only, with the key or the
//! sign-in cookie (S-3.4); the cross-site check covers the writes (S-3.18)
//! and the body is read as every route reads one (415, 413, 408). A read
//! runs under the edit lock within its time limit, a write as every
//! staging write does ([`crate::settings::stage::routes::write`]).

use std::sync::Arc;
use std::time::Duration;

use axum::extract::Request;
use axum::http::request::Parts;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use serde_json::Value;

use super::{TokenAnswer, TokenRequest, TokenResult, TokenStaged, answer, sent_token};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorItem, ErrorType};
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::settings::resources::{asked, body_of, current, set_at};
use crate::settings::revision;
use crate::settings::stage::dry_run::{self, Asked, DryRunAnswer};
use crate::settings::stage::refusals;
use crate::settings::stage::review::by::By;
use crate::settings::stage::routes::write::{Done, Outcome, staging_write};
use crate::settings::stage::routes::{late, not_set_up, ok, server_error, texts};
use crate::settings::view::{Staging, View, config};

/// How long a read may take, waiting for an edit included.
const DISK_WAIT: Duration = Duration::from_secs(10);

/// Where the token sits in a document `PUT /admin/config` takes, and so in
/// a refusal's pointers before they are moved to the body sent (E-1.5).
const POINTER: &str = "/config/hf";

/// The token's place in the settings.
const PATH: [&str; 2] = ["hf", "token"];

/// What the writes stage: the token, used from the next request after the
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
    pattern: "/admin/hf/token",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: get_token,
    lists_problems: true,
    doc: Operation {
        id: "get_hf_token",
        description: "Says whether a Hugging Face token is in use and where it comes from, never the token itself. \
            Its status (set, missing or reenter) and hint describe the token in use, and stored is the saved token's own status. \
            Its source is file (gateway.toml), environment (HF_TOKEN, which wins over a saved token), stored (saved from the Settings page), or null when there is none. \
            It also gives the settings' revision (also in ETag), which a write sends back, and changes nothing.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Where the token in use comes from.",
            content: Content::Json {
                schema: schema::<TokenAnswer>,
                example: include_str!("../examples/get_hf_token.json"),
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
    pattern: "/admin/hf/token",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Admin,
    handler: put_token,
    lists_problems: true,
    doc: Operation {
        id: "set_hf_token",
        description: "Stages a new Hugging Face token, saved encrypted at the apply and used from the next request to Hugging Face after it; on top of the staged edit when there is one. \
            Surrounding spaces and quotes are removed; what is left must be 1 to 512 characters. Text holding a ${...} reference can only be added by editing gateway.toml. \
            Refused with 422 set_by_environment while HF_TOKEN decides the token. \
            Send the revision you read (?revision= or If-Match); with ?dry_run=true it stages nothing and answers the changes the review would then show.",
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: &[],
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<TokenRequest>,
            example: include_str!("../examples/set_hf_token-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The staged files and the revision, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<TokenResult>,
                example: include_str!("../examples/set_hf_token.json"),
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
    pattern: "/admin/hf/token",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Admin,
    handler: delete_token,
    lists_problems: true,
    doc: Operation {
        id: "remove_hf_token",
        description: "Stages the removal of the Hugging Face token written in gateway.toml and of the one saved from the Settings page; HF_TOKEN is never changed. \
            Nothing changes until the apply. \
            Send the revision you read (?revision= or If-Match); with ?dry_run=true it stages nothing and answers the changes the review would then show.",
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: &[],
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The staged files and the revision, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<TokenResult>,
                example: include_str!("../examples/remove_hf_token.json"),
            },
        }],
    },
};

/// `GET /admin/hf/token` (S-17.8).
fn get_token(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return not_set_up();
        };
        let work = {
            let view = Arc::clone(&view);
            move || {
                view.notice_hand_edits();
                answer(&view, &staging)
            }
        };
        match view.edits().run(DISK_WAIT, work).await {
            Ok(Ok(found)) => {
                let tag = found.revision.clone();
                revision::with_etag(ok(&found), &tag)
            }
            Ok(Err(reason)) => server_error(
                "config_read_error",
                &format!("the Hugging Face token cannot be read: {reason}"),
                "the settings cannot be read; the Gateway's log says why",
            ),
            Err(why) => late("reading the Hugging Face token", &why),
        }
    })
}

/// `PUT /admin/hf/token` (S-17.8).
fn put_token(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let (parts, body) = request.into_parts();
        let asked = match asked(&parts) {
            Ok(asked) => asked,
            Err(error) => return error.structured().into_response(),
        };
        let token = match read_json(&parts, body).await {
            Ok(bytes) => sent_token(&bytes),
            Err(error) => Err(error),
        };
        match token {
            Ok(token) => stage(&gate, &parts, asked, Some(token)).await,
            Err(error) => error.structured().into_response(),
        }
    })
}

/// `DELETE /admin/hf/token` (S-17.8).
fn delete_token(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let (parts, _) = request.into_parts();
        match asked(&parts) {
            Ok(asked) => stage(&gate, &parts, asked, None).await,
            Err(error) => error.structured().into_response(),
        }
    })
}

/// S-17.8's refusal of a `PUT` while `HF_TOKEN` decides the token.
fn set_by_environment() -> ApiError {
    let message = "The Hugging Face token is set by the environment variable HF_TOKEN.";
    ApiError::new(
        axum::http::StatusCode::UNPROCESSABLE_ENTITY,
        ErrorType::InvalidRequest,
        "set_by_environment",
        message,
    )
    .with_errors(vec![ErrorItem::new(
        "/token".to_owned(),
        message.to_owned(),
        None,
    )])
}

/// The settings as they are now, for a token write.
fn settings_now(
    view: &View,
    staging: &Staging,
) -> Result<serde_json::Map<String, Value>, ApiError> {
    current(view.settings_file(), &staging.store).map_err(|reason| {
        tracing::error!("the settings cannot be read for a Hugging Face token write: {reason}");
        ApiError::new(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            ErrorType::Server,
            "config_read_error",
            "the settings file cannot be read; the Gateway's log says why",
        )
    })
}

/// Stages `token` as `[hf] token` (a new key), or its removal for `None`,
/// on the settings as they are now, as every staging write does. Any
/// `PUT`, even of `"***"`, is refused while `HF_TOKEN` decides (S-17.8),
/// judged by `gateway.toml` as it is on disk (S-2.2).
async fn stage(gate: &Arc<Gate>, parts: &Parts, asked: Asked, token: Option<String>) -> Response {
    let caller = By::of(&parts.extensions);
    let make = move |view: &View, staging: &Staging| {
        if token.is_some() {
            let var = |name: &str| std::env::var(name).ok();
            let decides = config::read_text(view.settings_file())
                .is_ok_and(|(_, disk)| refusals::token_set_by(&disk, &var));
            if decides {
                return Err(set_by_environment());
            }
        }
        let mut doc = settings_now(view, staging)?;
        set_at(&mut doc, &PATH, token.map(Value::String));
        Ok(body_of(&doc))
    };
    match staging_write(gate, (asked, caller), make, |_, _, _| ()).await {
        Ok(Done {
            outcome: Outcome::Staged(staged, _),
            revision,
            ..
        }) => {
            tracing::info!("staged a change to the Hugging Face token");
            ok(&TokenStaged {
                staged: texts(staged),
                revision,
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
            imported: None,
        }),
        Err(failed) => failed.repointed(POINTER).into_response(),
    }
}
