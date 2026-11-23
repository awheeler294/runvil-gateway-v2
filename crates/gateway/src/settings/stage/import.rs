//! Importing a whole configuration (E-1.21): `PUT /admin/config?import=true`
//! with `{"config": <an export>}`, an export being `GET /admin/config`'s
//! `config`. An import is a staging write (it needs the revision, can be a
//! dry run, and a new `${NAME}` reference is refused as in any other,
//! decision 406), with two differences:
//!
//! - A key given as `"***"` with no current key on this computer to keep
//!   is staged without a value (its status shows it is missing) instead of
//!   being refused, and named in `secrets_missing`; so is a header's
//!   `"***"` with no value to keep (decision 412).
//! - Each setting only a hand edit changes (S-2.11), and each model's `env`
//!   (S-11.24; decision 412), that differs from `gateway.toml` on disk is
//!   kept as it is on disk and named in `kept_from_disk`, instead of
//!   refusing the import.

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};
use toml::Table;

use super::refusals::at;
use crate::settings::view::config::{self, label};
use crate::settings::view::entries::SETTINGS;

/// What an import left out or kept (E-1.21).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct Imported {
    /// The key settings staged without a value: `"***"` with no key on
    /// this computer to keep.
    pub(crate) secrets_missing: Vec<String>,
    /// The settings only a hand edit changes that the import gave
    /// differently, left as they are on disk.
    pub(crate) kept_from_disk: Vec<String>,
}

/// Sets each setting only a hand edit changes in `sent` (the document
/// sent) to its value on disk (`disk`, as `GET /admin/config` shows it),
/// and each model's `env` to the same model's on disk (none for a model
/// not on disk); the names of those that differed, in order.
pub(crate) fn keep_from_disk(sent: &mut Map<String, Value>, disk: &Table) -> Vec<String> {
    let shown = config::object(disk, &|text| text.to_owned());
    let mut kept = Vec::new();
    for setting in SETTINGS.iter().filter(|setting| setting.hand_edit) {
        let on_disk = at(&shown, setting.name).cloned();
        if at(sent, setting.name) != on_disk.as_ref() {
            set_at(sent, setting.name, on_disk);
            kept.push(setting.name.to_owned());
        }
    }
    let models: Vec<(String, Option<Value>)> = shown
        .get("local_model")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let name = model.get("name")?.as_str()?.to_owned();
            Some((name, model.get("env").cloned()))
        })
        .collect();
    let Some(Value::Array(sent_models)) = sent.get_mut("local_model") else {
        return kept;
    };
    for (index, model) in sent_models.iter_mut().enumerate() {
        let Some(model) = model.as_object_mut() else {
            continue;
        };
        let name = model.get("name").and_then(Value::as_str);
        let on_disk = models
            .iter()
            .find(|(had, _)| Some(had.as_str()) == name)
            .and_then(|(_, env)| env.clone());
        let sent_env = model.get("env").filter(|env| !env.is_null());
        if sent_env != on_disk.as_ref() {
            let named = label(None, name, index);
            match on_disk {
                Some(env) => model.insert("env".to_owned(), env),
                None => model.remove("env"),
            };
            kept.push(format!("local_model.{named}.env"));
        }
    }
    kept
}

/// `sent` without the settings `kept` names (as [`keep_from_disk`] names
/// them): their values come from the file on disk, so a `${NAME}`
/// reference in one is the owner's own and is not checked against the
/// staged edit (decision 406 applies to the rest).
pub(crate) fn without(sent: &Map<String, Value>, kept: &[String]) -> Map<String, Value> {
    let mut left = sent.clone();
    for name in kept {
        let env = name
            .strip_prefix("local_model.")
            .and_then(|rest| rest.strip_suffix(".env"));
        let Some(model) = env else {
            set_at(&mut left, name, None);
            continue;
        };
        let Some(Value::Array(models)) = left.get_mut("local_model") else {
            continue;
        };
        for (index, entry) in models.iter_mut().enumerate() {
            let Some(entry) = entry.as_object_mut() else {
                continue;
            };
            if label(None, entry.get("name").and_then(Value::as_str), index) == model {
                entry.remove("env");
            }
        }
    }
    left
}

/// Sets `name` (`<section>.<key>`, with the section's own dots) in
/// `object` to `value`, or removes it for none.
fn set_at(object: &mut Map<String, Value>, name: &str, value: Option<Value>) {
    let mut parts: Vec<&str> = name.split('.').collect();
    let Some(key) = parts.pop() else {
        return;
    };
    let mut here = object;
    for part in parts {
        if value.is_none() && !here.contains_key(part) {
            return;
        }
        let next = here
            .entry(part.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if !next.is_object() {
            *next = Value::Object(Map::new());
        }
        let Some(next) = next.as_object_mut() else {
            return;
        };
        here = next;
    }
    match value {
        Some(value) => {
            here.insert(key.to_owned(), value);
        }
        None => {
            here.remove(key);
        }
    }
}

#[cfg(test)]
#[path = "import-tests.rs"]
mod tests;
