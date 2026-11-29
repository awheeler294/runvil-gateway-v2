//! The route the template check signs up: `POST /admin/validate-chat-template`
//! (S-11.22), for holders of the key or the sign-in cookie (S-3.6), from
//! other computers too (S-3.4). It checks a template by S-11.20 for the
//! Settings page, on a blocking task, without loading or saving anything.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType, json as answer};
use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::settings::TEMPLATE_LIMIT;

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static VALIDATE_CHAT_TEMPLATE: Route = Route {
    method: "POST",
    pattern: "/admin/validate-chat-template",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: validate_chat_template,
    lists_problems: false,
    doc: Operation {
        id: "check_chat_template",
        description: "Says whether a chat template, given as text, can be used as a local model's chat_template, without running it, loading anything or saving anything. \
            A blank or missing template passes. Otherwise it must parse as a Jinja template and use only the statements llama-server's template engine knows; the first problem is given as `Line <n>: ...`. \
            Templates above 524,288 bytes are refused.",
        tag: Tag::Loading,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<CheckRequest>,
            example: include_str!("examples/validate_chat_template-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "Whether the template can be used, and if not, why.",
            content: Content::Json {
                schema: schema::<Checked>,
                example: include_str!("examples/validate_chat_template.json"),
            },
        }],
    },
};

/// The check's body (S-11.22), for the OpenAPI document only: [`checked`]
/// reads the body itself, so its refusals keep the spec's words.
#[derive(Deserialize, JsonSchema)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
#[schemars(description = "The chat template to check (S-11.22).")]
pub(crate) struct CheckRequest {
    /// The template, as text; missing or null passes.
    #[serde(default)]
    pub(crate) template: Option<String>,
}

/// The check's answer (S-11.22).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "ChatTemplateCheck")]
pub(crate) struct Checked {
    /// Whether the template can be used.
    valid: bool,
    /// Why not, as `Line <n>: <message>`; null when it can.
    error: Option<String>,
}

/// The answer to the body `bytes`: the template checked by S-11.20, or
/// the refusal of a body that gives none (S-11.22).
pub(crate) async fn checked(bytes: &[u8]) -> Result<Checked, ApiError> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|error| ApiError::malformed(error.to_string()))?;
    let Value::Object(mut object) = value else {
        return Err(ApiError::malformed("the body is not a JSON object"));
    };
    let template = match object.remove("template") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text,
        Some(_) => return Err(ApiError::malformed("`template` must be a string")),
    };
    if template.len() > TEMPLATE_LIMIT {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorType::InvalidRequest,
            "chat_template_too_large",
            "Chat template exceeds the 524288-byte limit.",
        ));
    }
    let result = tokio::task::spawn_blocking(move || super::check(&template))
        .await
        .map_err(|error| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorType::Server,
                "blocking_task_failed",
                format!("checking the chat template failed: {error}"),
            )
        })?;
    Ok(Checked {
        valid: result.is_ok(),
        error: result.err(),
    })
}

/// `POST /admin/validate-chat-template` (S-11.22).
fn validate_chat_template(_gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let (parts, body) = request.into_parts();
        let answered = match read_json(&parts, body).await {
            Ok(bytes) => checked(&bytes).await,
            Err(error) => Err(error),
        };
        match answered {
            Ok(checked) => answer(
                StatusCode::OK,
                serde_json::to_vec(&checked).unwrap_or_default(),
            ),
            Err(error) => error.into_response(),
        }
    })
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
