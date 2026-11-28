//! The settings area's reading routes (part 26b): `GET /admin/config`
//! (S-2.6), the settings file as on disk and every setting's entry, and
//! `GET /admin/env` (S-2.3), which lists the variables the settings use by
//! name only. Neither shows a secret's value (S-2.12). No route writes
//! `.env`: `PUT /admin/env` is 405, as for any method a path is not served
//! with (S-4.17).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;

use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Tag, schema};
use crate::http::registry::{Access, Credential, ROUTES, Route, Scope};

use super::entries::Entry;
use super::{View, config, env};

/// How long the disk work of a read may take before 500
/// `blocking_task_failed` (decision 13).
const DISK_WAIT: Duration = Duration::from_secs(10);

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static ENV: Route = Route {
    method: "GET",
    pattern: "/admin/env",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: list_env,
    lists_problems: false,
    doc: Operation {
        id: "list_env_variables",
        description: "Lists, by name only, every variable in the .env file beside the settings file and every variable a ${NAME} in the settings file names: whether each has a value now, a short hint of it, and the settings that use it. \
            Values are never returned, and no route writes .env: it is edited by hand and read at the next start. \
            It changes nothing.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Every variable, by name.",
            content: Content::Json {
                schema: schema::<EnvAnswer>,
                example: include_str!("../examples/list_env_variables.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static CONFIG: Route = Route {
    method: "GET",
    pattern: "/admin/config",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: get_config,
    lists_problems: true,
    doc: Operation {
        id: "get_config",
        description: "Answers the settings file as it is on disk now, as JSON in TOML's shape, and every setting's entry: its value in effect, its default, where the value comes from, when a change takes effect and whether it can be changed through the Gateway. \
            A key written in the file shows as \"***\" (a ${NAME} reference as written), and so does a key saved from the Settings page; a secret's entry has no value, only its status and a short hint. \
            The values in effect can differ from the file when it was changed by hand after the start. \
            The entry of local.scan_dirs also lists each scan folder in effect (the settings file's, then those of --scan-dir): the folder as written, whether its subfolders are searched, where it comes from, its status looked at now (ok, missing, permission_denied, unreadable, partial, or slow when it could not be looked at in time) and the models found in it, named by their location codes for a program holding the key, and that of server.public_tunnel gives the public address's state (off, starting, running or failed), its address while running and the reason while failed, or why it was not started while it cannot be turned on yet. \
            It also gives the settings' revision (also in ETag), which a write sends back, and changes nothing.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The settings file and every setting.",
            content: Content::Json {
                schema: schema::<ConfigAnswer>,
                example: include_str!("../examples/get_config.json"),
            },
        }],
    },
};

/// `GET /admin/config`'s body (S-2.6).
#[derive(Serialize, JsonSchema)]
pub(crate) struct ConfigAnswer {
    /// The settings file as it is on disk now; secrets as `"***"`.
    #[schemars(schema_with = "crate::http::registry::operation::settings_file")]
    config: serde_json::Map<String, serde_json::Value>,
    /// Every setting's entry, by `<section>.<key>`.
    settings: BTreeMap<String, Entry>,
    /// The settings' revision (E-1.1), also in `ETag`.
    pub(crate) revision: String,
}

/// `GET /admin/config`'s answer, read now from `view`: the revision
/// first, then the content, so a change in between leaves the revision
/// stale and the next write is refused (E-1.2), never undoing it.
/// `between` runs between the two reads (a test hook).
pub(crate) fn config_answer(
    view: &View,
    between: &dyn Fn(),
) -> Result<ConfigAnswer, (std::path::PathBuf, String)> {
    let revision = view.revision();
    between();
    // The saved keys as they are on disk now, so a key an apply saved or
    // removed shows as it is (S-2.6).
    let saved = view
        .staging()
        .and_then(|staging| staging.store.raw().ok())
        .map_or_else(
            || view.report().saved().to_vec(),
            |keys| keys.iter().map(|raw| raw.setting().to_owned()).collect(),
        );
    let file = config::read(view.settings_file(), &saved);
    let settings = view.report().settings(&|name| std::env::var_os(name));
    file.map(|config| ConfigAnswer {
        config,
        settings,
        revision,
    })
    .map_err(|reason| (view.settings_file().to_path_buf(), reason))
}

/// `GET /admin/config` (S-2.6), with the scan folders' report under
/// `local.scan_dirs` (S-19.18): models named by their location codes unless
/// the caller came with the sign-in cookie (S-3.9).
fn get_config(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let paths = parts.extensions.get::<Credential>() == Some(&Credential::Cookie);
    Box::pin(async move {
        let view = Arc::clone(&gate.view);
        // A hand edit is noticed only while no edit runs: this never waits.
        let held = view.edits().try_hold();
        let work = tokio::task::spawn_blocking(move || {
            if let Some(_held) = held {
                view.notice_hand_edits();
            }
            config_answer(&view, &|| {})
        });
        let read = match tokio::time::timeout(DISK_WAIT, work).await {
            Ok(Ok(read)) => read,
            Ok(Err(error)) => {
                return task_failed(
                    "the settings file",
                    &format!("the disk work stopped: {error}"),
                );
            }
            Err(_) => return task_failed("the settings file", "the disk did not answer in time"),
        };
        match read {
            Ok(mut answer) => {
                if let Some(entry) = answer.settings.get_mut("server.public_tunnel") {
                    entry.tunnel = Some(gate.tunnel.report());
                }
                if let Some(entry) = answer.settings.get_mut("local.scan_dirs") {
                    // Answered in time whatever the drives do (S-19.41).
                    entry.folders = Some(Arc::clone(&gate.library).scan_folders(paths).await);
                }
                crate::settings::revision::with_etag(
                    json(
                        StatusCode::OK,
                        serde_json::to_vec(&answer).unwrap_or_default(),
                    ),
                    &answer.revision,
                )
            }
            Err((file, reason)) => {
                // The reason names the file and a line, never a value.
                tracing::error!(
                    "the settings file {} cannot be read: {reason}",
                    file.display()
                );
                ApiError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorType::Server,
                    "config_read_error",
                    "the settings file cannot be read; the Gateway's log says why",
                )
                .into_response()
            }
        }
    })
}

/// `GET /admin/env`'s body (S-2.3).
#[derive(Serialize, JsonSchema)]
pub(crate) struct EnvAnswer {
    /// The variables in `.env`, in its order, then those only the settings
    /// file names.
    variables: Vec<env::Variable>,
}

/// `GET /admin/env` (S-2.3).
fn list_env(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let settings_file = gate.view.settings_file().to_path_buf();
        let work = tokio::task::spawn_blocking(move || {
            env::list(&settings_file, &|name| std::env::var(name).ok())
        });
        let listed = match tokio::time::timeout(DISK_WAIT, work).await {
            Ok(Ok(listed)) => listed,
            Ok(Err(error)) => {
                return task_failed("the .env file", &format!("the disk work stopped: {error}"));
            }
            Err(_) => return task_failed("the .env file", "the disk did not answer in time"),
        };
        match listed {
            Ok(variables) => json(
                StatusCode::OK,
                serde_json::to_vec(&EnvAnswer { variables }).unwrap_or_default(),
            ),
            Err(problems) => {
                // The problems name the file and the line, never a value;
                // the answer names neither (S-3.9).
                for problem in &problems {
                    tracing::error!("{problem}");
                }
                ApiError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorType::Server,
                    "env_file_error",
                    "the .env file beside the settings file cannot be read; the Gateway's log says why",
                )
                .into_response()
            }
        }
    })
}

/// 500 `blocking_task_failed` for reading `what`, for `reason` (decision
/// 13).
fn task_failed(what: &str, reason: &str) -> Response {
    let message = format!("reading {what} failed: {reason}");
    tracing::error!("{message}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "blocking_task_failed",
        message,
    )
    .into_response()
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
