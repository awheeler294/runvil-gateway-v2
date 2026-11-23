//! How a secret is shown in place of its value (S-2.12): its `status` and
//! its `hint`, and `"***"` in the settings file's JSON (S-2.6).

use schemars::JsonSchema;
use serde::Serialize;

/// What `GET /admin/config` shows in place of a secret written as text, or
/// saved from the Settings page (S-2.6; OVERNIGHT-DECISIONS.md 358).
pub(crate) const STARS: &str = "***";

/// A secret's state (S-2.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "SecretStatus")]
pub(crate) enum Status {
    /// It has a value.
    Set,
    /// It has none.
    Missing,
    /// A saved key that cannot be read; it must be entered again (S-2.14).
    Reenter,
}

/// Whether `text` is one `${NAME}` reference and nothing else, shown as
/// written in place of a secret (S-2.6).
pub(crate) fn is_reference(text: &str) -> bool {
    text.strip_prefix("${")
        .and_then(|rest| rest.strip_suffix('}'))
        .is_some_and(|name| !name.is_empty() && !name.contains(['}', '$', '{']))
}

/// How the secret `value`, as the settings file holds it, is shown in its
/// JSON (S-2.6): one `${NAME}` reference as written, an empty text as it
/// is, anything else as `"***"`.
pub(crate) fn shown(value: &toml::Value) -> serde_json::Value {
    match value {
        toml::Value::String(text) if text.is_empty() || is_reference(text) => {
            serde_json::Value::String(text.clone())
        }
        _ => serde_json::Value::String(STARS.to_owned()),
    }
}

/// `value`'s hint (S-2.12): for a value longer than 10 characters its
/// first 3 characters, `…` and its last 4 (`sk-…6789`), otherwise `••••`;
/// `None` when there is no value.
pub(crate) fn hint(value: Option<&str>) -> Option<String> {
    let value = value.filter(|value| !value.is_empty())?;
    let chars: Vec<char> = value.chars().collect();
    if chars.len() > 10 {
        let first: String = chars.iter().take(3).collect();
        let last: String = chars.iter().skip(chars.len() - 4).collect();
        Some(format!("{first}\u{2026}{last}"))
    } else {
        Some("\u{2022}\u{2022}\u{2022}\u{2022}".to_owned())
    }
}

#[cfg(test)]
#[path = "secrets-tests.rs"]
mod tests;
