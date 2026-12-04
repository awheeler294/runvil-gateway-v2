//! The conversation tidied for the model server (S-5.21) and the check for
//! a reply the app started (S-5.22).

use serde_json::{Map, Value, json};

/// `messages` tidied (S-5.21): empty assistant turns removed, back-to-back
/// user turns merged (only when `merge_users`, that is, for a request that
/// is not a tool-or-format request), and all `system` and `developer`
/// turns joined into one `system` turn first.
pub(super) fn tidy(messages: &[Value], merge_users: bool) -> Vec<Value> {
    let kept: Vec<Value> = messages.iter().filter_map(without_empty).collect();
    let merged = if merge_users {
        merge(kept, "text")
    } else {
        kept
    };
    system_first(merged)
}

/// `items` of an Anthropic or Responses request tidied (S-5.32): empty
/// assistant turns removed and, only when `merge_users`, back-to-back
/// `user` turns merged (a text joined with a list becomes a part of type
/// `part`); system turns stay where they are (they are not
/// `text` parts there).
pub(super) fn tidy_items(items: &[Value], merge_users: bool, part: &str) -> Vec<Value> {
    let kept: Vec<Value> = items.iter().filter_map(without_empty).collect();
    if merge_users { merge(kept, part) } else { kept }
}

/// Whether the model server is asked to continue the last turn (S-5.22):
/// `continue_final_message` is `true` and the last message is an
/// `assistant` turn without tool calls that holds a started text.
pub(super) fn prefill(request: &Map<String, Value>) -> bool {
    if request.get("continue_final_message") != Some(&Value::Bool(true)) {
        return false;
    }
    let Some(Value::Object(last)) = request
        .get("messages")
        .and_then(Value::as_array)
        .and_then(|messages| messages.last())
    else {
        return false;
    };
    if last.get("role").and_then(Value::as_str) != Some("assistant") || has_tool_calls(last) {
        return false;
    }
    let started = match last.get("content") {
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(parts)) => {
            parts.iter().all(|part| part_text(part).is_some())
                && parts
                    .iter()
                    .any(|part| part_text(part).is_some_and(|text| !text.is_empty()))
        }
        _ => false,
    };
    started
        || last
            .get("reasoning_content")
            .and_then(Value::as_str)
            .is_some_and(|text| !text.trim().is_empty())
}

/// Whether `message` has a non-empty `tool_calls`.
fn has_tool_calls(message: &Map<String, Value>) -> bool {
    matches!(message.get("tool_calls"), Some(Value::Array(calls)) if !calls.is_empty())
}

/// The text of a text part `{"type": "text", "text": ...}`.
fn part_text(part: &Value) -> Option<&str> {
    if part.get("type").and_then(Value::as_str) != Some("text") {
        return None;
    }
    part.get("text").and_then(Value::as_str)
}

/// `message`, or `None` for an assistant turn with no content and no tool
/// calls; one holding `reasoning_content` stays with content `""`.
fn without_empty(message: &Value) -> Option<Value> {
    let Value::Object(object) = message else {
        return Some(message.clone());
    };
    if object.get("role").and_then(Value::as_str) != Some("assistant") || has_tool_calls(object) {
        return Some(message.clone());
    }
    let empty = match object.get("content") {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => text.is_empty(),
        Some(Value::Array(parts)) => parts.is_empty(),
        Some(_) => false,
    };
    if !empty {
        return Some(message.clone());
    }
    if object.get("reasoning_content").is_none_or(Value::is_null) {
        return None;
    }
    let mut kept = object.clone();
    kept.insert("content".to_owned(), Value::String(String::new()));
    Some(Value::Object(kept))
}

/// Back-to-back `user` turns made one.
fn merge(messages: Vec<Value>, part: &str) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for message in messages {
        let both_user = |a: &Value| a.get("role").and_then(Value::as_str) == Some("user");
        if let Some(previous) = out.last_mut()
            && both_user(previous)
            && both_user(&message)
            && let (Value::Object(first), Value::Object(second)) = (previous, &message)
        {
            join(first, second, part);
            continue;
        }
        out.push(message);
    }
    out
}

/// Puts the user turn `second` into `first`: two texts are joined with a
/// blank line (the other when one is empty), else both become lists of
/// text parts and are put together; a `name` they do not share is removed.
fn join(first: &mut Map<String, Value>, second: &Map<String, Value>, part: &str) {
    let content = match (first.get("content"), second.get("content")) {
        (Some(Value::String(a)), Some(Value::String(b))) => Value::String(if a.is_empty() {
            b.clone()
        } else if b.is_empty() {
            a.clone()
        } else {
            format!("{a}\n\n{b}")
        }),
        (a, b) => {
            let mut parts = as_parts(a, part);
            parts.extend(as_parts(b, part));
            Value::Array(parts)
        }
    };
    first.insert("content".to_owned(), content);
    if first.get("name") != second.get("name") {
        first.shift_remove("name");
    }
}

/// `content` as a list of parts: a text becomes one text part (none when
/// empty).
fn as_parts(content: Option<&Value>, part: &str) -> Vec<Value> {
    match content {
        Some(Value::String(text)) if !text.is_empty() => {
            vec![json!({"type": part, "text": text})]
        }
        Some(Value::Array(parts)) => parts.clone(),
        _ => Vec::new(),
    }
}

/// The turns' `system` and `developer` texts joined into one `system` turn
/// first; `messages` as they are when there is no such text.
fn system_first(messages: Vec<Value>) -> Vec<Value> {
    let is_system = |message: &Value| {
        matches!(
            message.get("role").and_then(Value::as_str),
            Some("system" | "developer")
        )
    };
    let texts: Vec<String> = messages
        .iter()
        .filter(|message| is_system(message))
        .map(|message| system_text(message.get("content")))
        .filter(|text| !text.is_empty())
        .collect();
    if texts.is_empty() {
        return messages;
    }
    let mut names = messages
        .iter()
        .filter(|message| is_system(message))
        .map(|message| message.get("name"));
    let first_name = names.next().flatten();
    let shared = first_name.filter(|_| names.all(|name| name == first_name));
    let mut system = Map::new();
    system.insert("role".to_owned(), json!("system"));
    system.insert("content".to_owned(), Value::String(texts.join("\n\n")));
    if let Some(name) = shared {
        system.insert("name".to_owned(), name.clone());
    }
    let mut out = vec![Value::Object(system)];
    out.extend(messages.into_iter().filter(|message| !is_system(message)));
    out
}

/// A system turn's text: a text itself, or a list's text parts joined with
/// a line break, empty texts skipped.
fn system_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(part_text)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

#[cfg(test)]
#[path = "history-tests.rs"]
mod tests;
