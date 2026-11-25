//! Anthropic's plain reply as an OpenAI chat completion (S-16.16): its
//! `text` blocks as `content`, its `thinking` blocks as
//! `reasoning_content`, its `tool_use` blocks as `tool_calls`, its
//! `stop_reason` as `finish_reason` and its token counts as `usage`. Other
//! block types are ignored.

use serde_json::{Map, Value, json};

/// Anthropic's `message` as a chat completion for the public model
/// `model`, made at `created` (Unix seconds).
pub(in crate::chat::online) fn reply(message: &Value, model: &str, created: u64) -> Value {
    let (mut text, mut thinking, mut calls) = (String::new(), String::new(), Vec::new());
    for block in message
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let field = |name: &str| block.get(name).and_then(Value::as_str).unwrap_or_default();
        match block.get("type").and_then(Value::as_str) {
            Some("text") => text.push_str(field("text")),
            Some("thinking") => thinking.push_str(field("thinking")),
            Some("tool_use") => {
                let input = block.get("input").cloned().unwrap_or_else(|| json!({}));
                calls.push(json!({
                    "id": block.get("id").cloned().unwrap_or(Value::Null),
                    "type": "function",
                    "function": {
                        "name": block.get("name").cloned().unwrap_or(Value::Null),
                        "arguments": input.to_string(),
                    },
                }));
            }
            _ => {}
        }
    }
    let mut answer = Map::new();
    answer.insert("role".to_owned(), json!("assistant"));
    let content = if text.is_empty() && !calls.is_empty() {
        Value::Null
    } else {
        Value::String(text)
    };
    answer.insert("content".to_owned(), content);
    if !thinking.is_empty() {
        answer.insert("reasoning_content".to_owned(), Value::String(thinking));
    }
    if !calls.is_empty() {
        answer.insert("tool_calls".to_owned(), Value::Array(calls));
    }
    let counts = message.get("usage");
    let count = |name: &str| {
        counts
            .and_then(|usage| usage.get(name))
            .and_then(Value::as_u64)
    };
    json!({
        "id": message.get("id").cloned().unwrap_or(Value::Null),
        "object": "chat.completion",
        "created": created,
        "model": model,
        "choices": [{
            "index": 0,
            "message": answer,
            "finish_reason": finish_reason(message.get("stop_reason").and_then(Value::as_str)),
        }],
        "usage": usage(count("input_tokens"), count("output_tokens")),
    })
}

/// The `finish_reason` for Anthropic's `stop_reason` (S-16.16).
pub(in crate::chat::online) fn finish_reason(stop_reason: Option<&str>) -> &'static str {
    match stop_reason {
        Some("max_tokens") => "length",
        Some("tool_use") => "tool_calls",
        Some("refusal") => "content_filter",
        _ => "stop",
    }
}

/// The OpenAI `usage` for Anthropic's token counts, a missing one being 0
/// (S-16.16).
pub(in crate::chat::online) fn usage(input: Option<u64>, output: Option<u64>) -> Value {
    let (prompt, completion) = (input.unwrap_or(0), output.unwrap_or(0));
    json!({
        "prompt_tokens": prompt,
        "completion_tokens": completion,
        "total_tokens": prompt.saturating_add(completion),
    })
}

#[cfg(test)]
#[path = "reply-tests.rs"]
mod tests;
