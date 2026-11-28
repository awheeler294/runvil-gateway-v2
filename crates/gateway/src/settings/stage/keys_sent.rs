//! Keys never pass through a key that may not send them (E-3.5): a
//! staging write from a named key whose scope is below `admin` that holds
//! new key text is refused with 403 `api_key_scope_refused` before
//! anything else is checked, so the text is never staged, logged or
//! written. New key text is a key's place holding text that is not
//! `"***"`, not a `${NAME}` reference, not blank and not null: the
//! Gateway's own key, the Hugging Face token, the web search's key, each
//! connection's key, and each value of a connection's `headers` (they are
//! keys too, OVERNIGHT-DECISIONS.md 397; the Gateway's choice). A model's
//! `env` is changed by hand only (S-11.24), so it is refused anyway.

use serde_json::{Map, Value};

use super::DOCUMENT;
use super::references::names_a_variable;
use crate::settings::view::secrets::STARS;

/// How to fix new key text from such a key (E-1.5).
pub(crate) const HINT: &str = "Stage it without the key (\"***\" keeps the current one); the owner enters keys on the Settings page.";

/// Whether `value` is new key text.
fn new_text(value: &Value) -> bool {
    value.as_str().is_some_and(is_new_key)
}

/// Whether `text`, sent where a key goes, is new key text: not blank, not
/// `"***"` and not a `${NAME}` reference (E-3.5).
pub(crate) fn is_new_key(text: &str) -> bool {
    !text.trim().is_empty() && text != STARS && !names_a_variable(text)
}

/// The JSON Pointer (RFC 6901) to `parts` in the body, under the document.
fn pointer(parts: &[&str]) -> String {
    parts.iter().fold(DOCUMENT.to_owned(), |mut at, part| {
        at.push('/');
        at.push_str(&part.replace('~', "~0").replace('/', "~1"));
        at
    })
}

/// Where the document `sent` holds new key text, as pointers into the
/// body, in document order.
pub(crate) fn sent_keys(sent: &Map<String, Value>) -> Vec<String> {
    let at = |path: &[&str]| {
        let (last, parents) = path.split_last()?;
        let mut table = sent;
        for part in parents {
            table = table.get(*part)?.as_object()?;
        }
        table.get(*last)
    };
    let mut found: Vec<String> = [
        &["server", "api_key"][..],
        &["hf", "token"],
        &["tools", "web_search", "api_key"],
    ]
    .into_iter()
    .filter(|path| at(path).is_some_and(new_text))
    .map(pointer)
    .collect();
    let endpoints = sent.get("endpoint").and_then(Value::as_array);
    for (place, entry) in endpoints.into_iter().flatten().enumerate() {
        let Some(entry) = entry.as_object() else {
            continue;
        };
        let place = place.to_string();
        if entry.get("api_key").is_some_and(new_text) {
            found.push(pointer(&["endpoint", &place, "api_key"]));
        }
        let headers = entry.get("headers").and_then(Value::as_object);
        for (name, value) in headers.into_iter().flatten() {
            if new_text(value) {
                found.push(pointer(&["endpoint", &place, "headers", name]));
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "keys_sent-tests.rs"]
mod tests;
