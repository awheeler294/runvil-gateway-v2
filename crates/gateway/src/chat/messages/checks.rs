//! The checks on an Anthropic request to a local model, after its
//! `system` turns are moved and before anything is loaded (S-5.4), in
//! order; the first problem is the answer, a 400 in Anthropic's shape
//! (S-4.8). Whole numbers and booleans are read as S-5.6 says
//! ([`super::super::read`]). The token count needs no `max_tokens`.

use serde_json::{Map, Value};

use super::super::read::{boolean, whole};
use crate::http::error::ApiError;

/// The block types a message that is not the assistant's may hold.
const USER_BLOCKS: [&str; 6] = [
    "text",
    "image",
    "tool_use",
    "tool_result",
    "search_result",
    "document",
];

/// The document sources the model server can read.
const DOCUMENT_SOURCES: [&str; 2] = ["text", "content"];

/// The server tools that still need a `name` without an `input_schema`.
const NAMED_TOOLS: [&str; 4] = ["bash_", "text_editor_", "computer_", "memory_"];

/// S-5.4's checks on `request`; `counting` on `/v1/messages/count_tokens`.
pub(super) fn check(request: &Map<String, Value>, counting: bool) -> Result<(), ApiError> {
    if let Some(Err(reason)) = present(request, "max_tokens").map(whole) {
        return refused(&format!("max_tokens: {reason}"));
    }
    let turns = match request.get("messages") {
        None => return refused("messages: required field is missing"),
        Some(Value::Array(turns)) => turns,
        Some(_) => return refused("messages: must be a list"),
    };
    for (at, turn) in turns.iter().enumerate() {
        message(at, turn)?;
    }
    if present(request, "system").is_some_and(|system| !system.is_string() && !system.is_array()) {
        return refused("system: must be a string or a list");
    }
    let tools = match present(request, "tools") {
        None => &Vec::new(),
        Some(Value::Array(tools)) => tools,
        Some(_) => return refused("tools: must be a list"),
    };
    for (at, tool) in tools.iter().enumerate() {
        tool_fields(at, tool)?;
    }
    if let Some(Err(reason)) = present(request, "stream").map(boolean) {
        return refused(&format!("stream: {reason}"));
    }
    if !counting && present(request, "max_tokens").is_none() {
        return refused("max_tokens: required field is missing");
    }
    tools.iter().try_for_each(tool_needs)
}

/// The checks on the message at `at`.
fn message(at: usize, turn: &Value) -> Result<(), ApiError> {
    let Some(turn) = turn.as_object() else {
        return refused(&format!("messages.{at}: must be an object"));
    };
    let role = turn.get("role");
    if role.and_then(Value::as_str) != Some("assistant") {
        for block in turn
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let kind = block.get("type").and_then(Value::as_str);
            if !kind.is_some_and(|kind| USER_BLOCKS.contains(&kind)) {
                return refused(&format!(
                    "messages.{at}: content block type {} is not supported in a user message",
                    named(kind)
                ));
            }
            if kind == Some("document") {
                let source = block
                    .get("source")
                    .and_then(|source| source.get("type"))
                    .and_then(Value::as_str);
                if !source.is_some_and(|source| DOCUMENT_SOURCES.contains(&source)) {
                    return refused(&format!(
                        "messages.{at}: document source type {} is not supported; only text and content documents can be read",
                        named(source)
                    ));
                }
            }
        }
    }
    match role {
        None => return refused(&format!("messages.{at}.role: required field is missing")),
        Some(Value::String(role)) if role == "user" || role == "assistant" => {}
        Some(_) => {
            return refused(&format!(
                "messages.{at}.role: must be one of user, assistant"
            ));
        }
    }
    match turn.get("content") {
        None => refused(&format!("messages.{at}.content: required field is missing")),
        Some(Value::String(_) | Value::Array(_)) => Ok(()),
        Some(Value::Null) if role.and_then(Value::as_str) == Some("assistant") => Ok(()),
        Some(_) => refused(&format!(
            "messages.{at}.content: must be a string or a list"
        )),
    }
}

/// The checks on the fields of the tool at `at`.
fn tool_fields(at: usize, tool: &Value) -> Result<(), ApiError> {
    let Some(tool) = tool.as_object() else {
        return refused(&format!("tools.{at}: must be an object"));
    };
    for field in ["type", "name", "description"] {
        if present(tool, field).is_some_and(|value| !value.is_string()) {
            return refused(&format!("tools.{at}.{field}: must be a string"));
        }
    }
    if present(tool, "input_schema").is_some_and(|schema| !schema.is_object()) {
        return refused(&format!("tools.{at}.input_schema: must be an object"));
    }
    Ok(())
}

/// What a tool needs: an `input_schema` unless it is a server tool (a
/// string `type`), and a `name` when it is a client tool.
fn tool_needs(tool: &Value) -> Result<(), ApiError> {
    let schema = tool.get("input_schema").filter(|schema| !schema.is_null());
    let kind = tool.get("type").and_then(Value::as_str);
    let name = tool.get("name").and_then(Value::as_str);
    if schema.is_none() && kind.is_none() {
        return refused(&format!(
            "Tool {} is missing required field 'input_schema'.",
            named(name)
        ));
    }
    let client = schema.is_some() || kind.is_some_and(named_server_tool);
    if client && name.is_none_or(str::is_empty) {
        return refused("Client tool is missing required field 'name'.");
    }
    Ok(())
}

/// Whether `kind` is one of the server tools that still take a name: a
/// known prefix followed by 8 digits.
fn named_server_tool(kind: &str) -> bool {
    NAMED_TOOLS.iter().any(|prefix| {
        kind.strip_prefix(prefix)
            .is_some_and(|date| date.len() == 8 && date.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

/// `value` in single quotes, or `(none)`.
fn named(value: Option<&str>) -> String {
    value.map_or_else(|| "(none)".to_owned(), |value| format!("'{value}'"))
}

/// `object`'s `field`, unless missing or `null`.
fn present<'a>(object: &'a Map<String, Value>, field: &str) -> Option<&'a Value> {
    object.get(field).filter(|value| !value.is_null())
}

/// The 400 with `message`.
fn refused<T>(message: &str) -> Result<T, ApiError> {
    Err(ApiError::malformed(message))
}

#[cfg(test)]
#[path = "checks-tests.rs"]
mod tests;
