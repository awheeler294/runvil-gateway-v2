//! `GET /admin/config`'s `config` (S-2.6): `gateway.toml` as it is on disk
//! now, as JSON in TOML's shape (sections as objects, arrays of tables as
//! arrays). A secret written as text shows as `"***"`, one `${NAME}`
//! reference as written (S-2.12); so do the values of `[[endpoint]]
//! headers` and of a model's `env` (OVERNIGHT-DECISIONS.md 397). A key saved from the Settings page shows
//! as `"***"` where the file has none, so a program that reads the settings
//! and stages them back keeps it (OVERNIGHT-DECISIONS.md 358); the
//! Gateway's own generated key is never staged (S-2.11), so it is left out.

use std::path::Path;

use serde_json::{Map, Value};
use toml::{Table, Value as Toml};

use super::secrets::{STARS, shown};
use crate::settings::store::{HF_TOKEN, OWN_KEY};

/// The setting of the web search's key (S-23.8).
const SEARCH_KEY: &str = "tools.web_search.api_key";

/// The settings file at `settings_file` as JSON, with `saved` naming the
/// settings that have a key saved from the Settings page; or why it cannot
/// be read, for the log (never a value from the file).
pub(crate) fn read(settings_file: &Path, saved: &[String]) -> Result<Map<String, Value>, String> {
    let (_, table) = read_text(settings_file)?;
    let mut json = object(&table, &|text| text.to_owned());
    add_saved(&mut json, saved);
    Ok(json)
}

/// The settings file at `settings_file` as it is on disk now: its text and
/// its table; or why it cannot be read, for the log (never a value from
/// the file). One on another computer, a device or in another app's
/// private folder is never read, nor one over 1 MiB.
pub(crate) fn read_text(settings_file: &Path) -> Result<(String, Table), String> {
    crate::settings::settings_file_place(settings_file).map_err(|refused| refused.to_string())?;
    let text = crate::settings::network::read_capped(settings_file)
        .map_err(|error| format!("cannot read it: {error}"))?;
    let table: Table = text
        .parse()
        .map_err(|error: toml::de::Error| match error.span() {
            Some(span) => {
                let line = text
                    .get(..span.start)
                    .unwrap_or(&text)
                    .matches('\n')
                    .count()
                    + 1;
                format!("it is not valid TOML (line {line})")
            }
            None => "it is not valid TOML".to_owned(),
        })?;
    Ok((text, table))
}

/// How the values of `[[endpoint]] headers` and a model's `env` are
/// given (OVERNIGHT-DECISIONS.md 397).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Values {
    /// As keys are shown ([`shown`]): what every answer gives.
    Hidden,
    /// As written, for comparing two files (the review's rows hide them,
    /// a staged edit's `"***"` are worked out before).
    Written,
}

/// Whether `key` holds a table whose values are keys: `[[endpoint]]
/// headers` and a model's `env` (OVERNIGHT-DECISIONS.md 397), wherever
/// they are, as with `api_key` and `token`.
pub(crate) fn holds_keys(key: &str) -> bool {
    matches!(key, "headers" | "env")
}

/// `table` as a JSON object, its texts shown through `text`. Every value
/// of a key named `api_key` or `token`, and of a table named `headers`
/// or `env`, wherever it is, is shown as a secret ([`shown`]), so even a
/// file changed by hand into another shape never shows a key.
pub(crate) fn object(table: &Table, text: &dyn Fn(&str) -> String) -> Map<String, Value> {
    object_as(table, text, Values::Hidden)
}

/// [`object`], with the values of `headers` and `env` given as `values`
/// says.
pub(crate) fn object_as(
    table: &Table,
    text: &dyn Fn(&str) -> String,
    values: Values,
) -> Map<String, Value> {
    table
        .iter()
        .map(|(key, value)| {
            let shown = if matches!(key.as_str(), "api_key" | "token") {
                shown(value)
            } else if values == Values::Hidden && holds_keys(key) {
                hidden(value)
            } else {
                json_as(value, text, values)
            };
            (key.clone(), shown)
        })
        .collect()
}

/// A table of keys (`headers`, `env`) as shown: each value as a secret
/// ([`shown`]), its names as written; anything but a table as a secret.
pub(crate) fn hidden(value: &Toml) -> Value {
    match value {
        Toml::Table(table) => Value::Object(
            table
                .iter()
                .map(|(name, value)| (name.clone(), shown(value)))
                .collect(),
        ),
        other => shown(other),
    }
}

/// `value` as JSON, its texts shown through `text`. A number JSON cannot
/// hold (not finite) is given as text.
pub(crate) fn json(value: &Toml, text: &dyn Fn(&str) -> String) -> Value {
    json_as(value, text, Values::Hidden)
}

/// [`json`], with the values of `headers` and `env` given as `values`
/// says.
pub(crate) fn json_as(value: &Toml, text: &dyn Fn(&str) -> String, values: Values) -> Value {
    match value {
        Toml::String(written) => Value::String(text(written)),
        Toml::Integer(number) => Value::from(*number),
        Toml::Float(number) => serde_json::Number::from_f64(*number)
            .map_or_else(|| Value::String(number.to_string()), Value::Number),
        Toml::Boolean(switch) => Value::Bool(*switch),
        Toml::Datetime(when) => Value::String(when.to_string()),
        Toml::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| json_as(item, text, values))
                .collect(),
        ),
        Toml::Table(table) => Value::Object(object_as(table, text, values)),
    }
}

/// How an entry of an array of tables is named in a setting's name: its
/// `id`, else its `name`, else its place from 1 (as `GET /admin/env`
/// names them).
pub(crate) fn label(id: Option<&str>, name: Option<&str>, index: usize) -> String {
    id.or(name)
        .map_or_else(|| (index + 1).to_string(), str::to_owned)
}

/// Shows each key of `saved` as `"***"` where `json` has none.
fn add_saved(json: &mut Map<String, Value>, saved: &[String]) {
    let saved: Vec<(String, String)> = saved
        .iter()
        .map(|setting| (setting.clone(), STARS.to_owned()))
        .collect();
    add_saved_as(json, &saved);
}

/// Shows each saved key of `saved` (its setting, and the text shown for
/// it) where `json` has none: the Hugging Face token in `[hf]` (made
/// when missing), the web search's key in `[tools.web_search]` when that
/// section is there, and a connection's key in its `[[endpoint]]` entry
/// when it is there. The Gateway's own key is never shown.
pub(crate) fn add_saved_as(json: &mut Map<String, Value>, saved: &[(String, String)]) {
    for (setting, text) in saved {
        let stars = || Value::String(text.clone());
        if setting == OWN_KEY {
            continue;
        }
        if setting == HF_TOKEN {
            if let Some(hf) = json
                .entry("hf")
                .or_insert_with(|| Value::Object(Map::new()))
                .as_object_mut()
            {
                hf.entry("token").or_insert_with(stars);
            }
        } else if setting == SEARCH_KEY {
            if let Some(search) = json
                .get_mut("tools")
                .and_then(Value::as_object_mut)
                .and_then(|tools| tools.get_mut("web_search"))
                .and_then(Value::as_object_mut)
            {
                search.entry("api_key").or_insert_with(stars);
            }
        } else if let Some(wanted) = setting
            .strip_prefix("endpoint.")
            .and_then(|rest| rest.strip_suffix(".api_key"))
            && let Some(Value::Array(entries)) = json.get_mut("endpoint")
        {
            for (index, entry) in entries.iter_mut().enumerate() {
                let Some(entry) = entry.as_object_mut() else {
                    continue;
                };
                let named = label(
                    entry.get("id").and_then(Value::as_str),
                    entry.get("name").and_then(Value::as_str),
                    index,
                );
                if named == wanted {
                    entry.entry("api_key").or_insert_with(stars);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "config-tests.rs"]
mod tests;
