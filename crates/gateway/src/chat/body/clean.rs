//! Clean-up for Claude Code and Codex requests (S-5.32): an Anthropic
//! Messages or a Responses request to a local model is cleaned up as a chat
//! is, after S-5.4's or S-5.5's checks and before the model server sees it.
//! The body is built new from the route's own public fields (the Gateway's
//! fields and llama-server's extras are left out, S-5.13's rule); tool
//! schemas and a Responses structured-reply schema are made safe
//! (S-5.17 to S-5.19's schema rules, [`super::schema`], [`super::optional`]);
//! the conversation is tidied as [`super::history`] does for a chat (empty
//! assistant turns removed, user turns merged unless tools or a JSON reply
//! are in play; system turns are not joined, since their parts are not
//! `text` parts); and the model's control words are disarmed and tools that
//! carry them dropped ([`super::words`], S-5.23 to S-5.26), a `tool_choice`
//! naming a dropped tool becoming `auto`. Key order is kept (S-5.16).

use serde_json::{Map, Value, json};

use super::{history, optional, schema, words};
use crate::chat::{messages, responses as route};
use crate::llama::words::Words;

/// The fields of Anthropic's Messages format.
const ANTHROPIC_FIELDS: [&str; 15] = [
    "model",
    "messages",
    "max_tokens",
    "system",
    "metadata",
    "stop_sequences",
    "stream",
    "temperature",
    "top_p",
    "top_k",
    "tools",
    "tool_choice",
    "thinking",
    "service_tier",
    "output_config",
];

/// The fields of OpenAI's Responses format.
const RESPONSES_FIELDS: [&str; 22] = [
    "model",
    "input",
    "instructions",
    "max_output_tokens",
    "max_tool_calls",
    "stream",
    "stream_options",
    "temperature",
    "top_p",
    "tools",
    "tool_choice",
    "parallel_tool_calls",
    "reasoning",
    "text",
    "metadata",
    "store",
    "include",
    "truncation",
    "user",
    "service_tier",
    "prompt_cache_key",
    "safety_identifier",
];

/// Whether a request for the model server's `path` is cleaned up here.
pub(crate) fn is_cleaned(path: &str) -> bool {
    path == messages::PATH || path == messages::COUNT_PATH || path == route::PATH
}

/// The body for `request` to the model server's `path`, started as
/// `started_as`, when `path` is cleaned up here.
pub(crate) fn cleaned(
    path: &str,
    request: &Map<String, Value>,
    started_as: &str,
    words: &Words,
) -> Option<Map<String, Value>> {
    if path == messages::PATH || path == messages::COUNT_PATH {
        Some(anthropic(request, started_as, words))
    } else if path == route::PATH {
        Some(responses(request, started_as, words))
    } else {
        None
    }
}

/// An Anthropic Messages (or count) request cleaned up.
pub(crate) fn anthropic(
    request: &Map<String, Value>,
    started_as: &str,
    words: &Words,
) -> Map<String, Value> {
    let mut body = kept(request, &ANTHROPIC_FIELDS, started_as);
    replace(&mut body, "system", |system| {
        words::content(system, &words.full)
    });
    replace(&mut body, "messages", |messages| {
        let Value::Array(turns) = messages else {
            return messages.clone();
        };
        let merge = !tools_offered(request) && !has_type(turns, &["tool_use", "tool_result"]);
        let mut tidied = words::messages(&history::tidy_items(turns, merge, "text"), words);
        for turn in &mut tidied {
            blocks(turn, words);
        }
        Value::Array(tidied)
    });
    tools(&mut body, words, "input_schema", json!({"type": "auto"}));
    body
}

/// A Responses request cleaned up.
pub(crate) fn responses(
    request: &Map<String, Value>,
    started_as: &str,
    words: &Words,
) -> Map<String, Value> {
    let mut body = kept(request, &RESPONSES_FIELDS, started_as);
    replace(&mut body, "instructions", |text| {
        words::content(text, &words.full)
    });
    replace(&mut body, "input", |input| {
        let Value::Array(items) = input else {
            return words::content(input, &words.full);
        };
        let format = request.get("text").and_then(|text| text.get("format"));
        let json_reply = matches!(
            format
                .and_then(|format| format.get("type"))
                .and_then(Value::as_str),
            Some("json_object" | "json_schema")
        );
        let merge = !tools_offered(request)
            && !json_reply
            && !has_type(items, &["function_call", "function_call_output"]);
        let mut tidied = words::messages(&history::tidy_items(items, merge, "input_text"), words);
        for item in &mut tidied {
            calls(item, words);
        }
        Value::Array(tidied)
    });
    if let Some(schema @ Value::Object(_)) = body
        .get_mut("text")
        .and_then(|text| text.get_mut("format"))
        .and_then(|format| format.get_mut("schema"))
    {
        schema::safe(schema);
    }
    tools(&mut body, words, "parameters", json!("auto"));
    body
}

/// A new body of the `fields` of `request`, in the caller's order, with
/// `model` as `started_as`.
fn kept(request: &Map<String, Value>, fields: &[&str], started_as: &str) -> Map<String, Value> {
    let mut body = Map::new();
    for (key, value) in request {
        if fields.contains(&key.as_str()) {
            body.insert(key.clone(), value.clone());
        }
    }
    body.insert("model".to_owned(), Value::String(started_as.to_owned()));
    body
}

/// `key` of `body`, when there, made by `change`.
fn replace(body: &mut Map<String, Value>, key: &str, change: impl FnOnce(&Value) -> Value) {
    if let Some(value) = body.get_mut(key) {
        let changed = change(value);
        *value = changed;
    }
}

/// Whether `request` offers a non-empty list of tools.
fn tools_offered(request: &Map<String, Value>) -> bool {
    matches!(request.get("tools"), Some(Value::Array(tools)) if !tools.is_empty())
}

/// Whether a turn or item has one of the `types` of block or item, as its
/// own `type` or in its `content`.
fn has_type(turns: &[Value], types: &[&str]) -> bool {
    let is = |value: &Value| {
        value
            .get("type")
            .and_then(Value::as_str)
            .is_some_and(|kind| types.contains(&kind))
    };
    turns.iter().any(|turn| {
        is(turn) || matches!(turn.get("content"), Some(Value::Array(parts)) if parts.iter().any(is))
    })
}

/// `tools` without the tools that carry control words, the others disarmed
/// and their `schema_key` schemas made safe (S-5.17, S-5.18); `auto` is
/// the `tool_choice` that replaces one naming a dropped tool.
fn tools(body: &mut Map<String, Value>, words: &Words, schema_key: &str, auto: Value) {
    let Some(offered) = body.get("tools") else {
        return;
    };
    let (mut tools, choice) = words::tools(offered, body.get("tool_choice"), words);
    if let Value::Array(list) = &mut tools {
        for tool in list {
            if let Some(schema @ Value::Object(_)) = tool.get_mut(schema_key) {
                schema::safe(schema);
                optional::any_order(schema);
            }
        }
    }
    // Every tool dropped: no `tools`, and a choice that wanted one (not
    // `none`) becomes `auto`, as for a dropped named tool (S-5.25).
    let all_dropped = matches!(&tools, Value::Array(list) if list.is_empty())
        && matches!(offered, Value::Array(list) if !list.is_empty());
    if all_dropped {
        body.shift_remove("tools");
        let wants = body
            .get("tool_choice")
            .is_some_and(|choice| !is_none(choice));
        if wants {
            body.insert("tool_choice".to_owned(), auto);
        }
        return;
    }
    body.insert("tools".to_owned(), tools);
    if choice.is_some() {
        body.insert("tool_choice".to_owned(), auto);
    }
}

/// Whether a `tool_choice` is `none`, as text or as a `type`.
fn is_none(choice: &Value) -> bool {
    let kind = choice.get("type").unwrap_or(choice);
    kind == "none"
}

/// `key` of `fields`, when there, with every string and key disarmed by
/// the full list.
fn full(fields: &mut Map<String, Value>, key: &str, words: &Words) {
    if let Some(value) = fields.get_mut(key) {
        *value = words::everything(value, &words.full);
    }
}

/// The blocks of an Anthropic turn that [`words::messages`] leaves: a tool
/// use's id, name and input, a tool result's id and content, thinking.
fn blocks(turn: &mut Value, words: &Words) {
    let Some(Value::Array(parts)) = turn.get_mut("content") else {
        return;
    };
    for part in parts {
        let Value::Object(fields) = part else {
            continue;
        };
        match fields.get("type").and_then(Value::as_str) {
            Some("tool_use") => ["id", "name", "input"]
                .iter()
                .for_each(|key| full(fields, key, words)),
            Some("tool_result") => {
                full(fields, "tool_use_id", words);
                if let Some(content) = fields.get_mut("content") {
                    *content = words::content(content, &words.full);
                }
            }
            Some("thinking") => full(fields, "thinking", words),
            _ => {}
        }
    }
}

/// The fields of a Responses item that [`words::messages`] leaves: a call's
/// id and arguments, a call's output, a reasoning item's summary.
fn calls(item: &mut Value, words: &Words) {
    let Value::Object(fields) = item else {
        return;
    };
    match fields.get("type").and_then(Value::as_str) {
        Some("function_call") => {
            full(fields, "call_id", words);
            if let Some(arguments) = fields.get_mut("arguments") {
                *arguments = words::arguments_of(arguments, &words.full);
            }
        }
        Some("function_call_output") => {
            full(fields, "call_id", words);
            if let Some(output) = fields.get_mut("output") {
                *output = words::content(output, &words.full);
            }
        }
        Some("reasoning") => {
            if let Some(summary) = fields.get_mut("summary") {
                *summary = words::content(summary, &words.full);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "clean-tests.rs"]
mod tests;
