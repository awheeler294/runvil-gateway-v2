//! The settings area's reading routes (part 26b): `GET /admin/env`
//! (S-2.3), which lists the variables the settings use by name only. No
//! route writes `.env`: `PUT /admin/env` is 405, as for any method a path
//! is not served with (S-4.17).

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
use crate::http::registry::{Access, ROUTES, Route};

use super::env;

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
    handler: list_env,
    doc: Operation {
        id: "list_env_variables",
        description: "Lists, by name only, every variable in the .env file beside the settings file and every variable a ${NAME} in the settings file names: whether each has a value now, a short hint of it, and the settings that use it. \
            Values are never returned, and no route writes .env: it is edited by hand and read at the next start. \
            It changes nothing.",
        tag: Tag::Settings,
        marks: Marks::READ,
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
            Ok(Err(error)) => return task_failed(&format!("the disk work stopped: {error}")),
            Err(_) => return task_failed("the disk did not answer in time"),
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

/// 500 `blocking_task_failed` for `reason` (decision 13).
fn task_failed(reason: &str) -> Response {
    let message = format!("reading the .env file failed: {reason}");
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
