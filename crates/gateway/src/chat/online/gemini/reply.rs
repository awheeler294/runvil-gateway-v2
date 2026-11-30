//! Gemini's plain reply as an OpenAI chat completion (S-16.19), and the
//! reading of a reply's parts that the stream shares (S-16.20).
//!
//! Only `candidates[0].content.parts` is read: parts with `thought: true`
//! are `reasoning_content`, other text parts `content`, and each
//! `functionCall` part a tool call `call_<i>`. `finishReason` gives
//! `finish_reason` (`tool_calls` whenever there are calls) and
//! `usageMetadata` gives `usage`.

use serde_json::{Map, Value, json};

use super::super::shapes::usage;

/// One reply's or event's parts, read (S-16.19).
#[derive(Debug, Default)]
pub(in crate::chat::online) struct Parts {
    /// The text parts without `thought: true`, joined.
    pub(in crate::chat::online) text: String,
    /// The text parts with `thought: true`, joined.
    pub(in crate::chat::online) thought: String,
    /// Each `functionCall`'s name and its args as compact JSON text.
    pub(in crate::chat::online) calls: Vec<(Value, String)>,
}

/// `answer`'s first candidate's parts, read.
pub(in crate::chat::online) fn parts(answer: &Value) -> Parts {
    let mut out = Parts::default();
    for part in candidate(answer)
        .and_then(|c| c.get("content"))
        .and_then(|content| content.get("parts"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(call) = part.get("functionCall") {
            let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
            let name = call.get("name").cloned().unwrap_or(Value::Null);
            out.calls.push((name, args.to_string()));
        } else if let Some(text) = part.get("text").and_then(Value::as_str) {
            if part.get("thought") == Some(&Value::Bool(true)) {
                out.thought.push_str(text);
            } else {
                out.text.push_str(text);
            }
        }
    }
    out
}

/// `answer`'s first candidate.
pub(in crate::chat::online) fn candidate(answer: &Value) -> Option<&Value> {
    answer.get("candidates")?.get(0)
}

/// The tool call `call_<index>` for `name` with `arguments`.
pub(in crate::chat::online) fn tool_call(index: usize, name: &Value, arguments: &str) -> Value {
    json!({
        "id": format!("call_{index}"),
        "type": "function",
        "function": {"name": name, "arguments": arguments},
    })
}

/// The OpenAI `usage` for `usageMetadata`, a missing count being 0.
pub(in crate::chat::online) fn usage_of(metadata: Option<&Value>) -> Value {
    let count = |name: &str| metadata.and_then(|m| m.get(name)).and_then(Value::as_u64);
    usage(count("promptTokenCount"), count("candidatesTokenCount"))
}

/// The chunks' and completion's id for a reply started at `created`.
pub(in crate::chat::online) fn id(created: u64) -> String {
    format!("chatcmpl-gemini-{created}")
}

/// Gemini's reply `answer` as a chat completion for the public model
/// `model`, made at `created` (Unix seconds).
pub(in crate::chat::online) fn reply(answer: &Value, model: &str, created: u64) -> Value {
    let Parts {
        text,
        thought,
        calls,
    } = parts(answer);
    let mut message = Map::new();
    message.insert("role".to_owned(), json!("assistant"));
    let content = if text.is_empty() && !calls.is_empty() {
        Value::Null
    } else {
        Value::String(text)
    };
    message.insert("content".to_owned(), content);
    if !thought.is_empty() {
        message.insert("reasoning_content".to_owned(), Value::String(thought));
    }
    let finish = if calls.is_empty() {
        let reason = candidate(answer).and_then(|c| c.get("finishReason"));
        finish_reason(reason.and_then(Value::as_str))
    } else {
        let calls = calls.into_iter().enumerate();
        let calls = calls.map(|(index, (name, arguments))| tool_call(index, &name, &arguments));
        message.insert("tool_calls".to_owned(), calls.collect());
        "tool_calls"
    };
    json!({
        "id": id(created),
        "object": "chat.completion",
        "created": created,
        "model": model,
        "choices": [{"index": 0, "message": message, "finish_reason": finish}],
        "usage": usage_of(answer.get("usageMetadata")),
    })
}

/// The `finish_reason` for Gemini's `finishReason` (S-16.19).
pub(in crate::chat::online) fn finish_reason(reason: Option<&str>) -> &'static str {
    match reason {
        Some("MAX_TOKENS") => "length",
        Some("SAFETY" | "RECITATION" | "BLOCKLIST" | "PROHIBITED_CONTENT" | "SPII") => {
            "content_filter"
        }
        _ => "stop",
    }
}

#[cfg(test)]
#[path = "reply-tests.rs"]
mod tests;
