//! What the Anthropic and Gemini translations share (S-16.15 to S-16.22):
//! reading the chat's fields, the OpenAI `usage` and chunks they write,
//! and the rule for a provider's error inside a stream.

use serde_json::{Map, Value, json};

use super::events::{error_event, written};

/// `chat`'s `field`, unless missing or `null`.
pub(super) fn given<'a>(chat: &'a Map<String, Value>, field: &str) -> Option<&'a Value> {
    chat.get(field).filter(|value| !value.is_null())
}

/// Whether the chat asks for the usage chunk
/// (`stream_options.include_usage: true`, S-16.15, S-16.17, S-16.20).
pub(super) fn wants_usage(chat: &Map<String, Value>) -> bool {
    chat.get("stream_options")
        .and_then(|options| options.get("include_usage"))
        == Some(&Value::Bool(true))
}

/// A system or tool turn's text: the string, or the `text` of each text
/// part joined with a line break, other parts ignored.
pub(super) fn texts(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// The OpenAI `usage` for a provider's input and output token counts, a
/// missing one being 0 (S-16.16, S-16.19).
pub(super) fn usage(input: Option<u64>, output: Option<u64>) -> Value {
    let (prompt, completion) = (input.unwrap_or(0), output.unwrap_or(0));
    json!({
        "prompt_tokens": prompt,
        "completion_tokens": completion,
        "total_tokens": prompt.saturating_add(completion),
    })
}

/// One chunk of the stream `id`, made at `created` for the public model
/// `model`, with `delta` and `finish`, written out (S-16.17, S-16.20).
pub(super) fn chunk(
    id: &str,
    created: u64,
    model: &str,
    delta: &Value,
    finish: Option<&str>,
) -> String {
    written(&json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": created,
        "model": model,
        "choices": [{"index": 0, "delta": delta, "finish_reason": finish}],
    }))
}

/// The usage chunk of the stream `id`: no choices, and `usage`.
pub(super) fn usage_chunk(id: &str, created: u64, model: &str, usage: &Value) -> String {
    written(&json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": created,
        "model": model,
        "choices": [],
        "usage": usage,
    }))
}

/// A provider's `error` object inside a stream as one event in the
/// contract's shape (S-16.22): its message (default `provider error`), and
/// the type and code for its numeric `code`, else for its name: Anthropic's
/// `type`, or Google's `status` (question 3's recommendation).
pub(super) fn stream_error(error: Option<&Value>) -> String {
    let field = |name: &str| error.and_then(|e| e.get(name));
    let message = field("message")
        .and_then(Value::as_str)
        .unwrap_or("provider error");
    let status = match field("code").and_then(Value::as_u64) {
        Some(code) => u16::try_from(code).unwrap_or(500),
        None => match field("type")
            .or_else(|| field("status"))
            .and_then(Value::as_str)
        {
            Some("rate_limit_error" | "RESOURCE_EXHAUSTED") => 429,
            Some("authentication_error" | "UNAUTHENTICATED") => 401,
            Some("permission_error" | "PERMISSION_DENIED") => 403,
            Some(
                "invalid_request_error"
                | "not_found_error"
                | "request_too_large"
                | "INVALID_ARGUMENT"
                | "NOT_FOUND"
                | "FAILED_PRECONDITION"
                | "OUT_OF_RANGE",
            ) => 400,
            _ => 500,
        },
    };
    error_event(message, status)
}
