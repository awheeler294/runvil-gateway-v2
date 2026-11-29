//! Anthropic `system` turns inside `messages` (S-5.7), moved before
//! anything else on both Anthropic routes, for local and online models.
//!
//! Walking `messages` in order, each `system` turn is removed and its text
//! ([`text_of`]) placed: before any other turn, or when blank, in
//! `system`; after a `user` turn, at that turn's end as a
//! `<system-reminder>` block (inside its last tool result when it holds
//! only those); after an `assistant` turn, held for the next `user` turn,
//! where the held notes go as one block at its start. Notes still held at
//! the end, and notes for a turn whose content is of another kind, go to
//! `system`. Claude Code's output-style reminder is dropped when a kept
//! text already holds it beside its style's heading line.

use std::fmt::Write as _;

use serde_json::{Map, Value, json};

/// The end of Claude Code's output-style reminder, after the style's name.
const STYLE_REMINDER: &str =
    " output style is active. Remember to follow the specific guidelines for this style.";

/// Where the walk is: the turns written, the notes held and the texts for
/// `system`.
#[derive(Debug, Default)]
struct Walk {
    out: Vec<Value>,
    held: Vec<String>,
    to_system: Vec<String>,
}

/// Moves the `system` turns of `request`'s `messages` (S-5.7); a request
/// with none is left as it is.
pub(in crate::chat) fn moved(request: &mut Map<String, Value>) {
    let Some(Value::Array(turns)) = request.get_mut("messages") else {
        return;
    };
    if !turns.iter().any(is_system) {
        return;
    }
    let turns = std::mem::take(turns);
    let mut kept: Vec<String> = Vec::new();
    if let Some(system) = request.get("system").filter(|value| !value.is_null()) {
        kept.push(text_of(Some(system)));
    }
    let mut walk = Walk::default();
    for mut turn in turns {
        if is_system(&turn) {
            let text = text_of(turn.get("content"));
            if repeated_reminder(&text, &kept) {
                continue;
            }
            kept.push(text.clone());
            walk.place(text);
            continue;
        }
        if role(&turn) == Some("user") && !walk.held.is_empty() {
            let held = std::mem::take(&mut walk.held);
            let note = held.iter().map(|text| wrap(text)).collect::<Vec<_>>();
            if !put(&mut turn, &note.join("\n"), true) {
                walk.to_system.extend(held);
            }
        }
        walk.out.push(turn);
    }
    let Walk {
        out,
        held,
        mut to_system,
    } = walk;
    to_system.extend(held);
    request.insert("messages".to_owned(), Value::Array(out));
    add_to_system(request, to_system);
}

impl Walk {
    /// Places one kept text.
    fn place(&mut self, text: String) {
        if text.trim().is_empty() {
            self.to_system.push(text);
            return;
        }
        let Some(last) = self.out.last_mut() else {
            self.to_system.push(text);
            return;
        };
        if role(last) == Some("user") {
            if !put(last, &wrap(&text), false) {
                self.to_system.push(text);
            }
        } else {
            self.held.push(text);
        }
    }
}

/// Whether `turn` is an object with `role` `"system"`.
fn is_system(turn: &Value) -> bool {
    role(turn) == Some("system")
}

/// `turn`'s role, when a string.
fn role(turn: &Value) -> Option<&str> {
    turn.get("role").and_then(Value::as_str)
}

/// `text` as a reminder note: itself when it already starts with one.
fn wrap(text: &str) -> String {
    if text.trim_start().starts_with("<system-reminder>") {
        text.to_owned()
    } else {
        format!("<system-reminder>\n{text}\n</system-reminder>")
    }
}

/// A text block.
fn block(text: &str) -> Value {
    json!({"type": "text", "text": text})
}

/// Puts the note `note` into the user turn `turn`: at its start when
/// `first`, else at its end; inside its first (or last) tool result when
/// it holds only those. `false` when its content is of another kind.
fn put(turn: &mut Value, note: &str, first: bool) -> bool {
    let Some(content) = turn.get_mut("content") else {
        return false;
    };
    let Some(blocks) = as_blocks(content) else {
        return false;
    };
    let only_results = !blocks.is_empty()
        && blocks
            .iter()
            .all(|block| block.get("type").and_then(Value::as_str) == Some("tool_result"));
    if only_results {
        let result = if first {
            blocks.first_mut()
        } else {
            blocks.last_mut()
        };
        return result.is_some_and(|result| into_result(result, note));
    }
    if first {
        blocks.insert(0, block(note));
    } else {
        blocks.push(block(note));
    }
    true
}

/// `content` as a list of blocks: a string becomes one text block (an
/// empty one an empty list); `None` for content of another kind.
fn as_blocks(content: &mut Value) -> Option<&mut Vec<Value>> {
    if let Value::String(text) = content {
        let text = std::mem::take(text);
        *content = Value::Array(if text.is_empty() {
            Vec::new()
        } else {
            vec![block(&text)]
        });
    }
    content.as_array_mut()
}

/// Puts `note` first inside the tool result `result`'s content, its own
/// content kept after it; `false` when that content is of another kind.
fn into_result(result: &mut Value, note: &str) -> bool {
    let Some(result) = result.as_object_mut() else {
        return false;
    };
    let content = result
        .entry("content")
        .or_insert_with(|| Value::Array(Vec::new()));
    if content.is_null() {
        *content = Value::Array(Vec::new());
    }
    match as_blocks(content) {
        Some(blocks) => {
            blocks.insert(0, block(note));
            true
        }
        None => false,
    }
}

/// Whether `text` is Claude Code's output-style reminder for a style whose
/// heading line a kept text holds, and a kept text already holds it.
fn repeated_reminder(text: &str, kept: &[String]) -> bool {
    let text = text.trim();
    let Some(style) = text.strip_suffix(STYLE_REMINDER) else {
        return false;
    };
    if style.is_empty() || style.contains('\n') {
        return false;
    }
    let heading = format!("# Output Style: {style}");
    kept.iter()
        .any(|kept| kept.lines().any(|line| line.trim_end() == heading))
        && kept
            .iter()
            .any(|kept| kept.split("\n\n").any(|part| part.trim() == text))
}

/// A system turn's text (S-5.7): a string as it is, nothing for a missing
/// or `null` content; a list's text blocks and its other items written
/// out, empty parts left out, joined by blank lines; any other value
/// written out.
fn text_of(content: Option<&Value>) -> String {
    match content {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .filter(|item| !item.is_null())
            .map(|item| match item {
                Value::String(text) => text.clone(),
                Value::Object(object)
                    if object.get("type").and_then(Value::as_str) == Some("text")
                        && object.get("text").is_some_and(Value::is_string) =>
                {
                    object
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                }
                other => written(other),
            })
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
        Some(other) => written(other),
    }
}

/// `value` written out in the style S-5.7 gives (Python's): single quotes,
/// `True`, `False` and `None`.
fn written(value: &Value) -> String {
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => quoted(text),
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(written).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(object) => {
            let pairs: Vec<String> = object
                .iter()
                .map(|(key, value)| format!("{}: {}", quoted(key), written(value)))
                .collect();
            format!("{{{}}}", pairs.join(", "))
        }
    }
}

/// `text` quoted as Python quotes a string: in single quotes, or double
/// ones when it holds a single quote and no double one.
fn quoted(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if other == quote => {
                out.push('\\');
                out.push(other);
            }
            other if other.is_control() => {
                let _ = write!(out, "\\x{:02x}", u32::from(other));
            }
            other => out.push(other),
        }
    }
    out.push(quote);
    out
}

/// Adds `texts` (only those holding something besides spaces) to
/// `request`'s `system`, which keeps its place (S-5.7).
fn add_to_system(request: &mut Map<String, Value>, texts: Vec<String>) {
    let texts: Vec<String> = texts
        .into_iter()
        .filter(|text| !text.trim().is_empty())
        .collect();
    if texts.is_empty() {
        return;
    }
    let fresh = |mut texts: Vec<String>| match texts.len() {
        1 => Value::String(texts.remove(0)),
        _ => Value::Array(texts.into_iter().map(|text| block(&text)).collect()),
    };
    match request.get_mut("system") {
        None => {
            request.insert("system".to_owned(), fresh(texts));
        }
        Some(slot @ Value::Null) => *slot = fresh(texts),
        Some(Value::String(system)) => {
            for text in texts {
                system.push_str("\n\n");
                system.push_str(&text);
            }
        }
        Some(Value::Array(blocks)) => blocks.extend(texts.into_iter().map(|text| block(&text))),
        Some(_) => {}
    }
}

#[cfg(test)]
#[path = "system-tests.rs"]
mod tests;
