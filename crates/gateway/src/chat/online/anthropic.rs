//! An OpenAI-style chat translated to Anthropic's Messages format and
//! back (S-16.15 to S-16.17, S-16.22): the request ([`request`]), the plain
//! reply ([`reply`]) and the stream ([`stream`]).
//!
//! The request (S-16.15): `model` is the model's `upstream`; `system` and
//! `developer` turns are joined into `system`; assistant turns keep their
//! text and their tool calls as `tool_use` blocks; `tool` turns become
//! `tool_result` blocks in a user message; other turns are user messages
//! (a user's empty message is left out, the owner's decision 477).
//! Text and picture parts become blocks, other known parts are dropped
//! (S-5.8); messages left without blocks are skipped, and neighbours of
//! the same role are merged. `max_tokens` is 4096 unless the chat gives
//! one; `temperature`, `top_p`, `stream`, `stop`, `tools` and
//! `tool_choice` are carried over in Anthropic's terms, and every other
//! field is left out.

pub(super) mod reply;
pub(super) mod stream;

use serde_json::{Map, Value, json};

/// The reply length asked for when the chat gives none (S-16.15).
const DEFAULT_MAX_TOKENS: u64 = 4096;

/// The request's body for Anthropic (S-16.15), `upstream` naming the model.
pub(super) fn request(chat: &Map<String, Value>, upstream: &str) -> Map<String, Value> {
    let (system, messages) = messages(chat.get("messages"));
    let mut body = Map::new();
    body.insert("model".to_owned(), Value::String(upstream.to_owned()));
    if let Some(system) = system {
        body.insert("system".to_owned(), Value::String(system));
    }
    body.insert("messages".to_owned(), Value::Array(messages));
    let length = given(chat, "max_completion_tokens")
        .or_else(|| given(chat, "max_tokens"))
        .cloned()
        .unwrap_or_else(|| json!(DEFAULT_MAX_TOKENS));
    body.insert("max_tokens".to_owned(), length);
    for field in ["temperature", "top_p", "stream"] {
        if let Some(value) = given(chat, field) {
            body.insert(field.to_owned(), value.clone());
        }
    }
    match chat.get("stop") {
        Some(Value::String(stop)) => {
            body.insert("stop_sequences".to_owned(), json!([stop]));
        }
        Some(Value::Array(stops)) => {
            body.insert("stop_sequences".to_owned(), Value::Array(stops.clone()));
        }
        _ => {}
    }
    if let Some(Value::Array(tools)) = chat.get("tools") {
        body.insert(
            "tools".to_owned(),
            tools.iter().filter_map(tool).collect::<Vec<_>>().into(),
        );
    }
    if let Some(choice) = chat.get("tool_choice").and_then(tool_choice) {
        body.insert("tool_choice".to_owned(), choice);
    }
    body
}

/// Whether the chat asks for the usage chunk
/// (`stream_options.include_usage: true`, S-16.15, S-16.17).
pub(super) fn wants_usage(chat: &Map<String, Value>) -> bool {
    chat.get("stream_options")
        .and_then(|options| options.get("include_usage"))
        == Some(&Value::Bool(true))
}

/// `chat`'s `field`, unless missing or `null`.
fn given<'a>(chat: &'a Map<String, Value>, field: &str) -> Option<&'a Value> {
    chat.get(field).filter(|value| !value.is_null())
}

/// The `system` text and the messages, skipped and merged (S-16.15).
fn messages(turns: Option<&Value>) -> (Option<String>, Vec<Value>) {
    let mut system: Vec<String> = Vec::new();
    let mut out: Vec<(&'static str, Vec<Value>)> = Vec::new();
    for turn in turns.and_then(Value::as_array).into_iter().flatten() {
        let content = turn.get("content");
        let (role, blocks) = match turn.get("role").and_then(Value::as_str) {
            Some("system" | "developer") => {
                system.push(texts(content));
                continue;
            }
            Some("assistant") => ("assistant", assistant(turn)),
            Some("tool") => ("user", vec![tool_result(turn)]),
            // A user's empty message is left out (decision 477).
            _ if content.and_then(Value::as_str) == Some("") => continue,
            _ => ("user", blocks(content)),
        };
        if blocks.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some((last, held)) if *last == role => held.extend(blocks),
            _ => out.push((role, blocks)),
        }
    }
    let messages = out
        .into_iter()
        .map(|(role, content)| json!({"role": role, "content": content}))
        .collect();
    ((!system.is_empty()).then(|| system.join("\n\n")), messages)
}

/// A system or tool turn's text: the string, or the `text` of each text
/// part joined with a line break, other parts ignored.
fn texts(content: Option<&Value>) -> String {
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

/// A content's blocks: a string as one text block, parts as [`part`] says.
fn blocks(content: Option<&Value>) -> Vec<Value> {
    match content {
        Some(Value::String(text)) => vec![json!({"type": "text", "text": text})],
        Some(Value::Array(parts)) => parts.iter().filter_map(part).collect(),
        _ => Vec::new(),
    }
}

/// An assistant turn's blocks: its content (an empty string dropped), then
/// each tool call as `tool_use`.
fn assistant(turn: &Value) -> Vec<Value> {
    let mut out = match turn.get("content") {
        Some(Value::String(text)) if text.is_empty() => Vec::new(),
        content => blocks(content),
    };
    for call in turn
        .get("tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let function = call.get("function");
        let field = |name: &str| function.and_then(|f| f.get(name));
        let input = field("arguments")
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .unwrap_or_else(|| json!({}));
        out.push(json!({
            "type": "tool_use",
            "id": call.get("id").cloned().unwrap_or(Value::Null),
            "name": field("name").cloned().unwrap_or(Value::Null),
            "input": input,
        }));
    }
    out
}

/// A tool turn as a `tool_result` block.
fn tool_result(turn: &Value) -> Value {
    json!({
        "type": "tool_result",
        "tool_use_id": turn.get("tool_call_id").cloned().unwrap_or(Value::Null),
        "content": texts(turn.get("content")),
    })
}

/// A content part as a block: text and pictures; other parts dropped.
fn part(part: &Value) -> Option<Value> {
    match part.get("type").and_then(Value::as_str)? {
        "text" => Some(json!({"type": "text", "text": part.get("text").cloned()?})),
        "image_url" => {
            let image = part.get("image_url")?;
            let url = image
                .as_str()
                .or_else(|| image.get("url").and_then(Value::as_str))?;
            let source = match url.strip_prefix("data:") {
                Some(rest) => {
                    let (media_type, data) = rest.split_once(";base64,")?;
                    json!({"type": "base64", "media_type": media_type, "data": data})
                }
                None => json!({"type": "url", "url": url}),
            };
            Some(json!({"type": "image", "source": source}))
        }
        _ => None,
    }
}

/// A `function` tool in Anthropic's terms; `None` for other kinds.
fn tool(tool: &Value) -> Option<Value> {
    if tool.get("type").and_then(Value::as_str) != Some("function") {
        return None;
    }
    let function = tool.get("function");
    let field = |name: &str| function.and_then(|f| f.get(name));
    let schema = field("parameters")
        .filter(|parameters| parameters.is_object())
        .cloned()
        .unwrap_or_else(|| json!({"type": "object"}));
    Some(json!({
        "name": field("name").cloned().unwrap_or(Value::Null),
        "description": field("description").and_then(Value::as_str).unwrap_or_default(),
        "input_schema": schema,
    }))
}

/// `tool_choice` in Anthropic's terms; `None` for any other value.
fn tool_choice(choice: &Value) -> Option<Value> {
    match choice {
        Value::String(choice) => match choice.as_str() {
            "auto" => Some(json!({"type": "auto"})),
            "none" => Some(json!({"type": "none"})),
            "required" => Some(json!({"type": "any"})),
            _ => None,
        },
        Value::Object(choice) if choice.get("type") == Some(&json!("function")) => {
            let name = choice.get("function")?.get("name")?;
            Some(json!({"type": "tool", "name": name}))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "anthropic-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "anthropic-fields-tests.rs"]
mod fields_tests;
