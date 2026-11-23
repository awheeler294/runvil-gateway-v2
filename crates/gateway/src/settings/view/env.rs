//! `GET /admin/env`'s list (S-2.3): every variable in `.env` and every
//! variable a `${...}` in the settings file names, with whether it is set
//! now, its hint (S-2.12) and the settings that refer to it. Never a
//! value.

use std::path::Path;

use schemars::JsonSchema;
use serde::Serialize;
use toml::{Table, Value};

use super::secrets::hint;
use crate::settings::dot_env;

/// One variable (S-2.3).
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct Variable {
    /// The variable's name.
    pub(crate) name: String,
    /// Whether it has a non-empty value now.
    pub(crate) set: bool,
    /// Its hint (S-2.12): the first 3 characters, `…` and the last 4 of a
    /// value longer than 10 characters, else `••••`; null when not set.
    pub(crate) hint: Option<String>,
    /// The settings that refer to it, for example `endpoint.openai.api_key`.
    pub(crate) used_by: Vec<String>,
}

/// The variables for the settings file `settings_file`, with `var` the
/// environment now; or, when `.env` cannot be read, the problems found
/// (naming the file and line, never a value).
pub(crate) fn list(
    settings_file: &Path,
    var: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<Variable>, Vec<String>> {
    let read = dot_env::read(&dot_env::beside(settings_file));
    if !read.problems.is_empty() {
        return Err(read.problems);
    }
    let mut found: Vec<Variable> = Vec::new();
    for (name, _) in &read.values {
        add(&mut found, name, None);
    }
    for (name, setting) in references_in(settings_file) {
        add(&mut found, &name, Some(setting));
    }
    for variable in &mut found {
        // The environment first (variables already set win, S-2.3), then
        // what `.env` holds now.
        let value = var(&variable.name).or_else(|| {
            read.values
                .iter()
                .find(|(name, _)| *name == variable.name)
                .map(|(_, value)| value.clone())
        });
        let value = value.filter(|value| !value.is_empty());
        variable.set = value.is_some();
        variable.hint = hint(value.as_deref());
    }
    Ok(found)
}

/// Adds `name` to `found` once, with `setting` among its `used_by`.
fn add(found: &mut Vec<Variable>, name: &str, setting: Option<String>) {
    let at = if let Some(at) = found.iter().position(|known| known.name == name) {
        at
    } else {
        found.push(Variable {
            name: name.to_owned(),
            set: false,
            hint: None,
            used_by: Vec::new(),
        });
        found.len() - 1
    };
    if let (Some(setting), Some(variable)) = (setting, found.get_mut(at))
        && !variable.used_by.contains(&setting)
    {
        variable.used_by.push(setting);
    }
}

/// Each `(variable, setting)` a `${...}` in the settings file names; none
/// when the file cannot be read (a network or device path, a drive with no
/// device now, or over 1 MiB, S-2.18) or is not TOML (its start-up check
/// names that).
pub(crate) fn references_in(settings_file: &Path) -> Vec<(String, String)> {
    let Ok(text) = crate::settings::network::read_capped(settings_file) else {
        return Vec::new();
    };
    let Ok(document) = text.parse::<Table>() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (key, value) in &document {
        walk(value, key, &mut found);
    }
    found
}

/// [`references_in`] for `value`, the setting `at`.
fn walk(value: &Value, at: &str, found: &mut Vec<(String, String)>) {
    match value {
        Value::String(text) => {
            for name in names(text) {
                found.push((name, at.to_owned()));
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                match item {
                    // An entry of an array of tables is named by its `id`
                    // or `name` (`endpoint.openai.api_key`).
                    Value::Table(table) => {
                        let label = ["id", "name"]
                            .iter()
                            .find_map(|key| table.get(*key).and_then(Value::as_str))
                            .map_or_else(|| (index + 1).to_string(), str::to_owned);
                        for (key, inner) in table {
                            walk(inner, &format!("{at}.{label}.{key}"), found);
                        }
                    }
                    item => walk(item, at, found),
                }
            }
        }
        Value::Table(table) => {
            for (key, inner) in table {
                walk(inner, &format!("{at}.{key}"), found);
            }
        }
        _ => {}
    }
}

/// The variables `${NAME}` references in `text` name, in order, found by
/// the start-up resolver itself ([`crate::settings::expand::resolve`]):
/// `$$` is a literal dollar sign, an unclosed `${` names nothing, and an
/// empty `${}` is skipped.
fn names(text: &str) -> Vec<String> {
    let found = std::cell::RefCell::new(Vec::<String>::new());
    let record = |name: &str| {
        let mut found = found.borrow_mut();
        if !name.is_empty() && !found.iter().any(|known| known == name) {
            found.push(name.to_owned());
        }
        Some(String::new())
    };
    // Only the names are wanted: an unclosed `${` ends the text.
    let _ = crate::settings::expand::resolve(text, &record);
    found.into_inner()
}

#[cfg(test)]
#[path = "env-tests.rs"]
mod tests;
