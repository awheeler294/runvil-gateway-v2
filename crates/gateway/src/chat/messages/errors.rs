//! Errors in Anthropic's shape on the Anthropic routes (S-4.8): every
//! answer that is not 2xx gets `{"type": "error", "request_id": null,
//! "error": {"type", "message"}}`, keeping its status and `Retry-After`,
//! its type from its status; a provider's body already in that shape
//! passes as it came (S-16.14). In a stream, an error event not already in
//! Anthropic's shape, the model server's (S-8.8) or the Gateway's own
//! (S-8.7), becomes `event: error` with that body, its type read from the
//! error; an early stream's error is the same event (S-8.2).

use axum::body::Bytes;
use axum::response::Response;
use serde_json::{Value, json};

use crate::http::error::ApiError;

/// The Anthropic error type for `status` (S-4.8).
fn kind(status: u16) -> &'static str {
    match status {
        400 => "invalid_request_error",
        401 => "authentication_error",
        403 => "permission_error",
        404 => "not_found_error",
        409 => "conflict_error",
        413 => "request_too_large",
        429 => "rate_limit_error",
        529 => "overloaded_error",
        _ => "api_error",
    }
}

/// Anthropic's error body with `kind` and `message`.
fn body_of(kind: &str, message: &str) -> Value {
    json!({"type": "error", "request_id": null, "error": {"type": kind, "message": message}})
}

/// Whether `value` is already an Anthropic error body.
fn is_anthropic(value: &Value) -> bool {
    value.get("type").and_then(Value::as_str) == Some("error")
        && value.get("error").is_some_and(Value::is_object)
}

/// The provider's own body of `error`, when it is already Anthropic's.
fn passed(error: &ApiError) -> Option<(&[u8], Value)> {
    let bytes = error.passed_body()?;
    let value: Value = serde_json::from_slice(bytes).ok()?;
    is_anthropic(&value).then_some((bytes, value))
}

/// The answer for `error` in Anthropic's shape.
pub(in crate::chat) fn response(error: ApiError) -> Response {
    let body = match passed(&error) {
        Some((bytes, _)) => bytes.to_vec(),
        None => body_of(kind(error.status().as_u16()), error.message())
            .to_string()
            .into_bytes(),
    };
    error.into_response_with(body)
}

/// An early stream's one error event for `error` (S-8.2).
pub(in crate::chat) fn early_event(error: &ApiError) -> Bytes {
    let body = match passed(error) {
        Some((_, value)) => value,
        None => body_of(kind(error.status().as_u16()), error.message()),
    };
    Bytes::from(format!("event: error\ndata: {body}\n\n"))
}

/// `event`, whose data is `data`, as sent on when it is an error event
/// (its data an object with `error`): unchanged when already Anthropic's,
/// else `event: error` with Anthropic's body (S-4.8, S-8.8); `None` for
/// any other event.
pub(in crate::chat) fn stream_event(event: &[u8], data: &str) -> Option<Vec<u8>> {
    let value: Value = serde_json::from_str(data).ok()?;
    let error = value.as_object()?.get("error")?;
    if is_anthropic(&value) {
        return Some(event.to_vec());
    }
    let named = error.get("type").and_then(Value::as_str);
    let numeric = error.get("code").and_then(Value::as_u64);
    let kind = match named {
        Some("invalid_request_error" | "exceed_context_size_error") => "invalid_request_error",
        _ if numeric == Some(400) => "invalid_request_error",
        Some("rate_limit_error") => "rate_limit_error",
        _ => "api_error",
    };
    let message = match error.get("message") {
        Some(Value::String(message)) => message.clone(),
        Some(other) => other.to_string(),
        None => match error {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        },
    };
    Some(format!("event: error\ndata: {}\n\n", body_of(kind, &message)).into_bytes())
}

/// The Gateway's own error event with `message` (S-8.7): its type is
/// `server_error`, so Anthropic's `api_error`.
pub(in crate::chat) fn own_event(message: &str) -> String {
    format!("event: error\ndata: {}\n\n", body_of("api_error", message))
}

#[cfg(test)]
#[path = "errors-tests.rs"]
mod tests;
