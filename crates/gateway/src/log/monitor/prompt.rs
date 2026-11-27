//! The prompt as readable text (S-21.16), never the request body: an
//! Anthropic `system` or a Responses `instructions` first, as
//! `system: <text>`, then each message (or Responses `input` item) as
//! `<role>: <text>`, joined by blank lines. A message's text parts are
//! joined by line breaks; pictures (`image_url`, `input_image`, `image`)
//! become `[image]` and other parts `[<their type>]`; an assistant turn
//! with tool calls and no text is `[tool calls]`. Old-style completions
//! keep their `prompt` (one that is not text, as its JSON). A Responses
//! item without a role is named by its type.

use serde_json::{Map, Value};

/// The prompt of the request `body` sent to `route`, as text.
pub(crate) fn text(route: &str, body: &Map<String, Value>) -> String {
    if route == "/v1/completions" {
        return match body.get("prompt") {
            Some(Value::String(prompt)) => prompt.clone(),
            Some(other) => other.to_string(),
            None => String::new(),
        };
    }
    let mut turns = Vec::new();
    for system in [body.get("system"), body.get("instructions")]
        .into_iter()
        .flatten()
    {
        turns.push(format!("system: {}", content(system)));
    }
    match body.get("input") {
        Some(Value::String(input)) => turns.push(format!("user: {input}")),
        Some(Value::Array(items)) => turns.extend(items.iter().map(turn)),
        _ => {}
    }
    if let Some(Value::Array(messages)) = body.get("messages") {
        turns.extend(messages.iter().map(turn));
    }
    turns.join("\n\n")
}

/// One message or Responses item as `<role>: <text>`; an item without a
/// role is named by its type.
fn turn(message: &Value) -> String {
    let role = message
        .get("role")
        .or_else(|| message.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("message");
    let mut text = message.get("content").map_or_else(String::new, content);
    let calls = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .is_some_and(|calls| !calls.is_empty());
    if text.is_empty() {
        if calls {
            "[tool calls]".clone_into(&mut text);
        } else if message.get("role").is_none() {
            text = format!("[{role}]");
        }
    }
    format!("{role}: {text}")
}

/// A message's content as text: text as it is, parts joined by line
/// breaks.
fn content(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts.iter().map(part).collect::<Vec<_>>().join("\n"),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// One part of a message: its text, `[image]` for a picture, else
/// `[<its type>]`.
fn part(part: &Value) -> String {
    if let Value::String(text) = part {
        return text.clone();
    }
    let kind = part.get("type").and_then(Value::as_str).unwrap_or("part");
    match (kind, part.get("text")) {
        ("text" | "input_text" | "output_text", Some(Value::String(text))) => text.clone(),
        ("image_url" | "input_image" | "image", _) => "[image]".to_owned(),
        _ => format!("[{kind}]"),
    }
}

#[cfg(test)]
#[path = "prompt-tests.rs"]
mod tests;
