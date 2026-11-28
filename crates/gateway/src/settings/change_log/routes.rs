//! `GET /admin/config-log` (E-1.19): the change log, newest first. This
//! computer only, with the key (`read` scope or more, E-1.18) or the
//! sign-in cookie (S-3.4); the cross-site check covers it (S-3.18). It takes no
//! body. It notices a hand edit first when no edit runs (it never waits
//! for one), within its time limit (decision 13).

use std::sync::Arc;
use std::time::Duration;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::{Action, Author, limit};
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::settings::lock::Late;
use crate::settings::stage::review::rows::Change;
use crate::settings::stage::routes::{late, not_set_up, ok};
use crate::settings::view::View;

/// How long reading the log may take, waiting for an edit included.
const LOG_WAIT: Duration = Duration::from_secs(10);

/// `?limit=` (E-1.19), for the OpenAPI document.
const LIMIT: Parameter = Parameter {
    name: "limit",
    description: "How many entries to answer, newest first: 1 to 1000 (default 100).",
    required: false,
    schema: schema::<u32>,
    example: "20",
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static CONFIG_LOG: Route = Route {
    method: "GET",
    pattern: "/admin/config-log",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: get_log,
    lists_problems: true,
    doc: Operation {
        id: "config_log",
        description: "Lists the changes made to the configuration, newest first: each staging write, revert and apply, with who made it and the rows of the change set, each named API key made or revoked (its id, name and scope), and each hand edit of the settings file the Gateway noticed. \
            Keys show only as \"***\" or null, and a ${NAME} reference as written, never its value. Dry runs and refused writes are not listed; the newest 1000 entries are kept. It changes nothing.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: &[],
        query: &[LIMIT],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The newest entries.",
            content: Content::Json {
                schema: schema::<LogAnswer>,
                example: include_str!("../examples/config_log.json"),
            },
        }],
    },
};

/// `GET /admin/config-log`'s answer (E-1.19).
#[derive(Serialize, JsonSchema)]
pub(crate) struct LogAnswer {
    /// The entries, newest first.
    #[schemars(with = "Vec<LogEntry>")]
    entries: Vec<Value>,
}

/// One entry of the change log (E-1.19), for the OpenAPI document only:
/// the route answers the entries as the file holds them.
#[derive(JsonSchema)]
#[schemars(rename = "ConfigLogEntry")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the route answers the file's entries"
)]
struct LogEntry {
    /// When, in RFC 3339.
    at: String,
    /// What was done.
    action: Action,
    /// Who did it.
    by: Author,
    /// The settings' revision after it (E-1.1).
    revision: String,
    /// The rows of the change set (E-1.15); empty for a hand edit and the
    /// key actions.
    changes: Vec<Change>,
    /// For a named key made or revoked: its id.
    id: Option<String>,
    /// For a named key made or revoked: its name.
    name: Option<String>,
    /// For a named key made or revoked: its scope.
    scope: Option<String>,
}

/// `GET /admin/config-log` (E-1.19).
fn get_log(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let limit = match limit(request.uri().query().unwrap_or_default()) {
            Ok(limit) => limit,
            Err(error) => return error.structured().into_response(),
        };
        match read_now(Arc::clone(&gate.view), limit).await {
            Ok(None) => not_set_up(),
            Ok(Some(Ok(entries))) => ok(&LogAnswer { entries }),
            Ok(Some(Err(error))) => {
                tracing::error!("the change log cannot be read: {error}");
                ApiError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorType::Server,
                    "config_log_error",
                    "the change log cannot be read; the Gateway's log says why",
                )
                .into_response()
            }
            Err(why) => late("reading the change log", &why),
        }
    })
}

/// The newest `limit` entries of `view`'s change log, a hand edit noticed
/// first while no edit runs (it never waits for one, as `GET
/// /admin/config` and `config-dirty`); `None` without staging.
async fn read_now(
    view: Arc<View>,
    limit: usize,
) -> Result<Option<std::io::Result<Vec<Value>>>, Late> {
    let Some(staging) = view.staging().cloned() else {
        return Ok(None);
    };
    let held = view.edits().try_hold();
    let work = tokio::task::spawn_blocking(move || {
        if let Some(_held) = held {
            view.notice_hand_edits();
        }
        Some(staging.change_log.read(limit))
    });
    match tokio::time::timeout(LOG_WAIT, work).await {
        Ok(Ok(read)) => Ok(read),
        Ok(Err(error)) => Err(Late::Stopped(error.to_string())),
        Err(_) => Err(Late::TimedOut),
    }
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
