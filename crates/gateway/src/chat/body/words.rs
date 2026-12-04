//! Control words in a chat to a local model (S-5.24, S-5.25): each match of
//! the model's lists in the conversation gets a plain space after its first
//! character, and a tool that carries one in a name or an exact value is
//! dropped.

use serde_json::{Map, Value};

use crate::llama::words::{Matcher, Words};

/// The schema keys whose object holds property names (S-5.25).
const NAME_KEYS: [&str; 6] = [
    "properties",
    "patternProperties",
    "$defs",
    "definitions",
    "dependentSchemas",
    "dependencies",
];

/// The schema keys whose value must be written exactly (S-5.25).
const VALUE_KEYS: [&str; 10] = [
    "enum", "const", "required", "pattern", "default", "format", "$ref", "$id", "$anchor",
    "$schema",
];

/// `messages` disarmed (S-5.24).
pub(super) fn messages(messages: &[Value], words: &Words) -> Vec<Value> {
    messages
        .iter()
        .map(|message| turn(message, words))
        .collect()
}

/// One message disarmed: its content with the list for its role, its
/// other text fields with the full list, and `tool_calls` kept on an
/// assistant's turn only.
fn turn(message: &Value, words: &Words) -> Value {
    let Value::Object(fields) = message else {
        return message.clone();
    };
    let role = fields
        .get("role")
        .and_then(Value::as_str)
        .map(|role| role.trim().to_ascii_lowercase());
    let assistant = matches!(role.as_deref(), Some("assistant" | "model"));
    let own = if assistant { &words.turn } else { &words.full };
    let mut out = Map::new();
    for (key, value) in fields {
        let changed = match key.as_str() {
            "content" => content(value, own),
            "name" | "reasoning_content" | "reasoning" | "thinking" | "tool_call_id" => {
                everything(value, &words.full)
            }
            "tool_calls" if !assistant => continue,
            "tool_calls" => calls(value, &words.full),
            _ => value.clone(),
        };
        out.insert(key.clone(), changed);
    }
    Value::Object(out)
}

/// A content: a text, the `text` of each part of a list, or every string
/// and key of an object.
pub(super) fn content(value: &Value, list: &Matcher) -> Value {
    match value {
        Value::String(text) => Value::String(list.disarm(text)),
        Value::Array(parts) => Value::Array(
            parts
                .iter()
                .map(|part| match part {
                    Value::Object(fields)
                        if matches!(fields.get("text"), Some(Value::String(_))) =>
                    {
                        let mut fields = fields.clone();
                        if let Some(Value::String(text)) = fields.get_mut("text") {
                            *text = list.disarm(text);
                        }
                        Value::Object(fields)
                    }
                    other => other.clone(),
                })
                .collect(),
        ),
        Value::Object(_) => everything(value, list),
        other => other.clone(),
    }
}

/// `value` with every string and key disarmed.
pub(super) fn everything(value: &Value, list: &Matcher) -> Value {
    match value {
        Value::String(text) => Value::String(list.disarm(text)),
        Value::Array(items) => {
            Value::Array(items.iter().map(|item| everything(item, list)).collect())
        }
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, item)| (list.disarm(key), everything(item, list)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// An assistant's tool calls: each `id`, `function.name` and
/// `function.arguments` disarmed.
fn calls(value: &Value, list: &Matcher) -> Value {
    let Value::Array(calls) = value else {
        return value.clone();
    };
    Value::Array(
        calls
            .iter()
            .map(|call| {
                let Value::Object(fields) = call else {
                    return call.clone();
                };
                let mut fields = fields.clone();
                if let Some(id) = fields.get_mut("id") {
                    *id = everything(id, list);
                }
                if let Some(Value::Object(function)) = fields.get_mut("function") {
                    if let Some(name) = function.get_mut("name") {
                        *name = everything(name, list);
                    }
                    if let Some(arguments) = function.get_mut("arguments") {
                        *arguments = arguments_of(arguments, list);
                    }
                }
                Value::Object(fields)
            })
            .collect(),
    )
}

/// Arguments: JSON text with every string and key inside disarmed, written
/// back only when something changed; text that is not JSON as it is.
pub(super) fn arguments_of(arguments: &Value, list: &Matcher) -> Value {
    let Value::String(text) = arguments else {
        return everything(arguments, list);
    };
    let Ok(parsed) = serde_json::from_str::<Value>(text) else {
        return arguments.clone();
    };
    let changed = everything(&parsed, list);
    match serde_json::to_string(&changed) {
        Ok(written) if changed != parsed => Value::String(written),
        _ => arguments.clone(),
    }
}

/// `tools` without the tools that carry a word of the model's full list,
/// the others disarmed, and `choice` as `"auto"` when it names a dropped
/// tool (S-5.25).
pub(super) fn tools(
    tools: &Value,
    choice: Option<&Value>,
    words: &Words,
) -> (Value, Option<Value>) {
    let Value::Array(list) = tools else {
        return (tools.clone(), None);
    };
    let mut kept = Vec::new();
    let mut dropped: Vec<&str> = Vec::new();
    for tool in list {
        let name = function_field(tool, "name").and_then(Value::as_str);
        if carries(tool, &words.full) {
            tracing::warn!(
                "Dropping tool \"{}\": its name or schema carries a control word of the model",
                name.unwrap_or_default()
            );
            dropped.extend(name);
        } else {
            kept.push(everything(tool, &words.full));
        }
    }
    let named = choice
        .and_then(|choice| function_field(choice, "name"))
        .and_then(Value::as_str);
    let choice = named
        .filter(|named| dropped.contains(named))
        .map(|_| Value::String("auto".to_owned()));
    (Value::Array(kept), choice)
}

/// A field of a tool's (or a choice's) `function`, else of the tool itself
/// (an Anthropic or Responses tool has no `function`, S-5.32).
fn function_field<'a>(tool: &'a Value, key: &str) -> Option<&'a Value> {
    tool.get("function")
        .and_then(|function| function.get(key))
        .or_else(|| tool.get(key))
}

/// Whether `tool`'s name or schema carries a word (S-5.25).
fn carries(tool: &Value, list: &Matcher) -> bool {
    let named = function_field(tool, "name")
        .and_then(Value::as_str)
        .is_some_and(|name| list.finds(name));
    let schema = function_field(tool, "parameters").or_else(|| tool.get("input_schema"));
    named || schema.is_some_and(|schema| in_schema(schema, list))
}

/// Whether a word is in a property name or an exact value of `schema`.
fn in_schema(schema: &Value, list: &Matcher) -> bool {
    match schema {
        Value::Object(fields) => fields.iter().any(|(key, value)| match key.as_str() {
            "examples" => false,
            "dependentRequired" => match value {
                Value::Object(names) => names
                    .iter()
                    .any(|(name, needs)| list.finds(name) || any_string(needs, list)),
                other => any_string(other, list),
            },
            key if NAME_KEYS.contains(&key) => match value {
                Value::Object(names) => names.iter().any(|(name, sub)| {
                    list.finds(name)
                        || match sub {
                            Value::Array(_) => any_string(sub, list),
                            other => in_schema(other, list),
                        }
                }),
                other => in_schema(other, list),
            },
            key if VALUE_KEYS.contains(&key) => any_string(value, list),
            _ => in_schema(value, list),
        }),
        Value::Array(items) => items.iter().any(|item| in_schema(item, list)),
        _ => false,
    }
}

/// Whether a word is in a string or a key anywhere in `value`.
fn any_string(value: &Value, list: &Matcher) -> bool {
    match value {
        Value::String(text) => list.finds(text),
        Value::Array(items) => items.iter().any(|item| any_string(item, list)),
        Value::Object(fields) => fields
            .iter()
            .any(|(key, item)| list.finds(key) || any_string(item, list)),
        _ => false,
    }
}

#[cfg(test)]
#[path = "words-tests.rs"]
mod tests;
