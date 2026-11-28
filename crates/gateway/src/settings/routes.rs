//! The routes the settings area signs up: `GET /admin/profiles` (C-7.1)
//! and `POST /admin/switch-profile` (C-7.3, S-10.26), answered from the
//! profiles the settings file defines and the saved selection
//! ([`super::profiles`]).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::profiles::{SwitchError, Switched};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PROFILES: Route = Route {
    method: "GET",
    pattern: "/admin/profiles",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: profiles,
    lists_problems: false,
    doc: Operation {
        id: "list_profiles",
        description: "Lists the names of the profiles the settings file defines, in the file's order. \
            A profile is the set of models loaded when the Gateway starts. \
            It changes nothing; its ETag is the settings' revision. \
            To see which profile is running, use get_status; to choose the one the next start uses, use switch_profile instead.",
        tag: Tag::Status,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Every profile.",
            content: Content::Json {
                schema: schema::<Profiles<'static>>,
                example: include_str!("examples/list_profiles.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static SWITCH: Route = Route {
    method: "POST",
    pattern: "/admin/switch-profile",
    access: Access::KeyOrCookie,
    scope: Scope::Admin,
    handler: switch,
    lists_problems: false,
    doc: Operation {
        id: "switch_profile",
        description: "Saves which profile the Gateway starts with next time, or no profile when the name is null. \
            It loads and unloads nothing now: the running models stay until the Gateway is restarted, and the answer says whether a restart is needed. \
            A name the settings file does not define is refused and changes nothing. \
            To list the profiles, use list_profiles; to load or unload one model now, use load_model or unload_model instead.",
        tag: Tag::Status,
        marks: Marks {
            applies: Applies::AtOnce,
            restart: true,
            destructive: false,
        },
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<SwitchRequest>,
            example: include_str!("examples/switch_profile-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The selection was saved.",
            content: Content::Json {
                schema: schema::<SwitchAnswer>,
                example: include_str!("examples/switch_profile.json"),
            },
        }],
    },
};

/// `GET /admin/profiles`'s body (C-7.1).
#[derive(Serialize, JsonSchema)]
pub(crate) struct Profiles<'a> {
    /// Every profile's name, in the settings file's order.
    profiles: &'a [String],
}

/// `GET /admin/profiles`: every profile, in order (C-7.1).
fn profiles(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let body = Profiles {
            profiles: &gate.profiles.names(),
        };
        let answer = json(
            StatusCode::OK,
            serde_json::to_vec(&body).unwrap_or_default(),
        );
        // The revision only in ETag: the body is the contract's (C-7.1,
        // E-1.1). A disk too slow to read it leaves the header out.
        let view = Arc::clone(&gate.view);
        let read = tokio::task::spawn_blocking(move || view.revision());
        match tokio::time::timeout(REVISION_WAIT, read).await {
            Ok(Ok(revision)) => crate::settings::revision::with_etag(answer, &revision),
            _ => answer,
        }
    })
}

/// How long `GET /admin/profiles` waits for the revision.
const REVISION_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// `POST /admin/switch-profile`'s body (C-7.3), for the OpenAPI document
/// only: the route reads the body itself, so its refusals keep the
/// contract's code.
#[derive(Deserialize, JsonSchema)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
#[schemars(description = "The profile to start with next time (C-7.3).")]
pub(crate) struct SwitchRequest {
    /// A profile's name, as list_profiles gives it, or null for no
    /// profile.
    pub(crate) name: Option<String>,
}

/// `POST /admin/switch-profile`'s answer (C-7.3).
#[derive(Serialize, JsonSchema)]
pub(crate) struct SwitchAnswer {
    /// The selection now saved, or null for no profile.
    profile: Option<String>,
    /// Whether it differs from the running profile, so a restart is needed
    /// to start it.
    restart_required: bool,
}

/// A 400 `switch_failed` with `message` (C-7.3).
fn switch_failed(message: String) -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        ErrorType::InvalidRequest,
        "switch_failed",
        message,
    )
}

/// The name a switch's body asks for: a text, or `None` for null.
async fn wanted(request: Request) -> Result<Option<String>, ApiError> {
    const SHAPE: &str = "{\"name\": \"<profile>\"} or {\"name\": null}";
    let (parts, body) = request.into_parts();
    let bytes = read_json(&parts, body).await?;
    let expected = |detail: &str| switch_failed(format!("expected {SHAPE}: {detail}"));
    let object = match serde_json::from_slice(&bytes) {
        Ok(Value::Object(object)) => object,
        Ok(_) => return Err(expected("the body is not a JSON object")),
        Err(error) => return Err(expected(&error.to_string())),
    };
    match object.get("name") {
        Some(Value::String(name)) => Ok(Some(name.clone())),
        Some(Value::Null) => Ok(None),
        Some(_) => Err(expected("`name` is not a string or null")),
        None => Err(expected("`name` is missing")),
    }
}

/// `POST /admin/switch-profile` (C-7.3, S-10.26).
fn switch(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let switched = async {
            let name = wanted(request).await?;
            let profiles = Arc::clone(&gate.profiles);
            let done = tokio::task::spawn_blocking(move || profiles.switch(name.as_deref()))
                .await
                .map_err(|error| task_failed(&error.to_string()))?;
            match done {
                Ok(switched) => Ok(switched),
                Err(SwitchError::Malformed(message)) => Err(switch_failed(message)),
                Err(SwitchError::Undefined(message)) => Err(ApiError::new(
                    StatusCode::NOT_FOUND,
                    ErrorType::InvalidRequest,
                    "profile_not_found",
                    message,
                )),
                Err(SwitchError::Write(reason)) => Err(write_error(&reason)),
            }
        };
        match switched.await {
            Ok(Switched {
                profile,
                restart_required,
            }) => {
                if let Some(name) = &profile {
                    tracing::info!("saved the profile selection \"{name}\"");
                } else {
                    tracing::info!("saved the profile selection: no profile");
                }
                let body = SwitchAnswer {
                    profile,
                    restart_required,
                };
                json(
                    StatusCode::OK,
                    serde_json::to_vec(&body).unwrap_or_default(),
                )
            }
            Err(error) => error.into_response(),
        }
    })
}

/// 500 `blocking_task_failed`: the task saving the selection failed
/// (C-11.2).
fn task_failed(reason: &str) -> ApiError {
    let message = format!("saving the profile selection failed: {reason}");
    tracing::error!("{message}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "blocking_task_failed",
        message,
    )
}

/// 500 `config_write_error`: the selection could not be saved (C-11.2).
/// The reason, with the file's path, goes to the log only.
fn write_error(reason: &str) -> ApiError {
    tracing::error!("{reason}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "config_write_error",
        "the profile selection could not be saved; the Gateway's log says why",
    )
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
