//! The checks on a chat to a local model before its model is loaded or
//! switched (S-5.1 steps 4 and 5; decisions 430 and 439 put them here, and
//! `n` and the model before them in [`super`]). Every refusal is a 400 in
//! the contract's envelope; the first problem found is the answer.
//!
//! [`before_switch`] is S-5.3's checks and then S-5.8's, [`before_load`]
//! S-5.9, S-5.10 and S-5.11 in that order, [`template::refused`] S-5.12,
//! and [`kind`] the model's kind (C-11.3, S-16.5) for every route that
//! needs a chat model. The whole numbers and booleans of S-5.3 are read as
//! S-5.6 says ([`super::read`]).

mod template;

use serde_json::{Map, Value};

use super::online::{unknown_parts, unsupported};
use super::read::boolean;
use crate::http::Gate;
use crate::http::error::ApiError;
use crate::library::hide::public_name;
use crate::llama::models::ModelKind;

pub(super) use template::refused as tools_refused;

/// The roles a message may have (S-5.3).
const ROLES: [&str; 5] = ["system", "user", "assistant", "tool", "developer"];

/// A 400 `malformed_request` about `param` with `message`.
fn malformed(message: impl Into<String>, param: Option<&'static str>) -> ApiError {
    let error = ApiError::malformed(message);
    match param {
        Some(param) => error.with_param(param),
        None => error,
    }
}

/// `request`'s `key` when present and not `null`.
fn given<'a>(request: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    request.get(key).filter(|value| !value.is_null())
}

/// The refusal of a local model that is not a chat model, for a route
/// that needs one (C-11.3, S-16.5's words); a model whose kind is not
/// known yet passes.
pub(super) fn kind(gate: &Gate, name: &str) -> Result<(), ApiError> {
    match super::embeddings::kind_of(gate, name) {
        Some(found) if found != ModelKind::Chat => Err(super::embeddings::kind_mismatch(
            &public_name(name),
            found,
            ModelKind::Chat,
        )),
        _ => Ok(()),
    }
}

/// S-5.3's checks, in order, then unknown content parts (S-5.8).
pub(super) fn before_switch(request: &Map<String, Value>) -> Result<(), ApiError> {
    let messages = match request.get("messages") {
        None => {
            return Err(malformed(
                "messages: required field is missing",
                Some("messages"),
            ));
        }
        Some(Value::Array(messages)) => messages,
        Some(_) => return Err(malformed("messages: must be a list", Some("messages"))),
    };
    for (at, message) in messages.iter().enumerate() {
        let Some(message) = message.as_object() else {
            return Err(malformed(
                format!("messages.{at}: must be an object"),
                Some("messages"),
            ));
        };
        match message.get("role") {
            None => {
                return Err(malformed(
                    format!("messages.{at}.role: required field is missing"),
                    Some("messages"),
                ));
            }
            Some(Value::String(role)) if ROLES.contains(&role.as_str()) => {}
            Some(_) => {
                return Err(malformed(
                    format!("messages.{at}.role: must be one of {}", ROLES.join(", ")),
                    Some("messages"),
                ));
            }
        }
    }
    if let Some(Err(reason)) = given(request, "stream").map(boolean) {
        return Err(malformed(format!("stream: {reason}"), Some("stream")));
    }
    let spoken = |message: &Value| {
        !matches!(
            message.get("role").and_then(Value::as_str),
            Some("system" | "developer")
        )
    };
    if !messages.iter().any(spoken) {
        return Err(malformed(
            "At least one non-system message is required.",
            None,
        ));
    }
    if let Some(choice) = given(request, "tool_choice").and_then(Value::as_object)
        && choice.get("type").and_then(Value::as_str) == Some("function")
    {
        let named = choice
            .get("function")
            .and_then(|function| function.get("name"))
            .and_then(Value::as_str)
            .is_some_and(|name| !name.trim().is_empty());
        if !named {
            return Err(malformed(
                "Invalid 'tool_choice': the forced function must have a 'name'.",
                Some("tool_choice"),
            ));
        }
    }
    unknown_parts(request)
}

/// S-5.9's reply length and seed checks, S-5.10's refusals of word
/// probabilities, then S-5.11's refusals of several answers, in order.
pub(super) fn before_load(request: &Map<String, Value>) -> Result<(), ApiError> {
    for field in ["max_completion_tokens", "max_tokens"] {
        match given(request, field).map(positive) {
            None | Some(Some(true)) => {}
            Some(Some(false)) => {
                return Err(ApiError::malformed(format!(
                    "'{field}' must be at least 1."
                )));
            }
            Some(None) => {
                return Err(ApiError::malformed(format!(
                    "'{field}' must be an integer."
                )));
            }
        }
    }
    if given(request, "seed").is_some_and(|seed| positive(seed).is_none()) {
        return Err(ApiError::malformed("'seed' must be an integer."));
    }
    if !matches!(
        request.get("logprobs"),
        None | Some(Value::Null | Value::Bool(false))
    ) {
        return Err(unsupported(
            "logprobs is not supported for chat completions.",
            None,
        ));
    }
    if given(request, "top_logprobs").is_some() {
        return Err(unsupported(
            "top_logprobs is not supported for chat completions.",
            None,
        ));
    }
    if request
        .get("n")
        .and_then(Value::as_i64)
        .is_some_and(|n| n > 1)
    {
        if tool_or_format(request) {
            return Err(unsupported(
                "n > 1 is not supported for GGUF tool or response_format passthrough.",
                None,
            ));
        }
        if given(request, "stream").is_some_and(|stream| boolean(stream) == Ok(true)) {
            return Err(unsupported(
                "n > 1 is not supported for streaming GGUF chat completions.",
                None,
            ));
        }
    }
    Ok(())
}

/// For S-5.9: `None` when `value` is not a whole JSON number (a fraction,
/// text, `true` and `false` are not), else whether it is at least 1.
fn positive(value: &Value) -> Option<bool> {
    let Value::Number(number) = value else {
        return None;
    };
    if let Some(n) = number.as_i64() {
        return Some(n >= 1);
    }
    if number.as_u64().is_some() {
        return Some(true);
    }
    number
        .as_f64()
        .filter(|float| float.is_finite() && float.fract() == 0.0)
        .map(|float| float >= 1.0)
}

/// Whether `request` offers tools: a non-empty `tools` list with
/// `tool_choice` missing, `null` or anything but `"none"` (S-5.1).
fn offers_tools(request: &Map<String, Value>) -> bool {
    matches!(request.get("tools"), Some(Value::Array(tools)) if !tools.is_empty())
        && given(request, "tool_choice") != Some(&Value::String("none".to_owned()))
}

/// Whether a message holds tool history: the role `tool`, or an
/// `assistant` message with a non-empty `tool_calls` (S-5.1).
fn tool_history(request: &Map<String, Value>) -> bool {
    let Some(Value::Array(messages)) = request.get("messages") else {
        return false;
    };
    messages.iter().any(
        |message| match message.get("role").and_then(Value::as_str) {
            Some("tool") => true,
            Some("assistant") => {
                matches!(message.get("tool_calls"), Some(Value::Array(calls)) if !calls.is_empty())
            }
            _ => false,
        },
    )
}

/// Whether `request` is a tool-or-format request (S-5.1): it offers tools,
/// holds tool history, or asks for a JSON reply.
pub(super) fn tool_or_format(request: &Map<String, Value>) -> bool {
    let json_reply = matches!(
        request
            .get("response_format")
            .and_then(|format| format.get("type"))
            .and_then(Value::as_str),
        Some("json_object" | "json_schema")
    );
    offers_tools(request) || tool_history(request) || json_reply
}

#[cfg(test)]
#[path = "checks-tests.rs"]
mod tests;
