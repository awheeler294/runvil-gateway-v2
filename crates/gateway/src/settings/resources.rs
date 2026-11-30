//! The rules every resource route shares (E-1.6; feature 37a, part 37a-e):
//! the routes of E-1.7 to E-1.14 each read and change one part of the
//! settings, and all of them stage the same way.
//!
//! - A write makes its change on the settings as they are now: the staged
//!   edit when there is one, else `gateway.toml`, both as
//!   `GET /admin/config` shows them, keys as `"***"` (which keeps them) and
//!   references as written ([`current`]); the settings only a hand edit
//!   changes (S-2.11) are taken from the file on disk, so a write leaving
//!   them out never changes them. The result is staged exactly as
//!   `PUT /admin/config` stages a document
//!   ([`crate::settings::stage::routes::write`]): the revision (E-1.2), the
//!   dry run (E-1.4), every check of S-2.4 and S-2.5, the hand-edit rule,
//!   keys and references (S-2.7; decisions 398, 406, 411), who staged it
//!   (E-1.15) and the change log (E-1.19). A refusal points into the body
//!   the route took (E-1.5).
//! - `PATCH` is JSON Merge Patch (RFC 7396, [`merge_patch`]); its body is
//!   read whatever JSON `Content-Type` it has, or none.
//! - Keys show only as `{status, hint}` (S-2.12), `"***"` or null.
//!
//! The settings sections are [`sections`] (E-1.7), the local model
//! entries [`local_models`] (E-1.8), the online model entries
//! [`online_models`] (E-1.9), the aliases [`aliases`] (E-1.11) and the
//! profiles [`profiles`] (E-1.12), these three through [`named`]; one
//! connection (E-1.10) is in [`endpoints`].

use std::path::Path;

use axum::http::request::Parts;
use serde_json::{Map, Value, json};

use crate::http::error::ApiError;
use crate::settings::stage::dry_run::{self, Asked};
use crate::settings::stage::review;
use crate::settings::store::Store;
use crate::settings::view::config;
use crate::settings::view::entries::SETTINGS;

pub(crate) mod aliases;
pub(crate) mod endpoints;
pub(crate) mod local_models;
pub(crate) mod named;
pub(crate) mod online_models;
pub(crate) mod profiles;
pub(crate) mod routes;
pub(crate) mod secrets;
pub(crate) mod sections;
pub(crate) mod stt_models;

/// `patch` merged into `target` as RFC 7396 says: a member set to null is
/// removed, an object merges into an object, anything else replaces.
pub(crate) fn merge_patch(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    if let Value::Object(target) = target {
        for (name, value) in patch {
            if value.is_null() {
                target.remove(name);
            } else {
                merge_patch(target.entry(name.clone()).or_insert(Value::Null), value);
            }
        }
    }
}

/// The settings a resource route changes (E-1.6): the staged edit when
/// there is one, else `settings_file` with the keys saved in `store`, as
/// `GET /admin/config` shows them; the settings only a hand edit changes
/// (S-2.11) as the file on disk has them. Why, when a file cannot be read
/// (for the log; never a value).
pub(crate) fn current(settings_file: &Path, store: &Store) -> Result<Map<String, Value>, String> {
    let saved: Vec<String> = store
        .raw()
        .unwrap_or_default()
        .iter()
        .map(|raw| raw.setting().to_owned())
        .collect();
    let disk = config::read(settings_file, &saved)?;
    let Some(mut staged) = review::staged_config(settings_file, store)? else {
        return Ok(disk);
    };
    for setting in SETTINGS.iter().filter(|setting| setting.hand_edit) {
        let path: Vec<&str> = setting.name.split('.').collect();
        set_at(&mut staged, &path, at(&disk, &path).cloned());
    }
    Ok(staged)
}

/// The value at `path` in `object`.
pub(crate) fn at<'a>(object: &'a Map<String, Value>, path: &[&str]) -> Option<&'a Value> {
    let (last, parents) = path.split_last()?;
    let mut table = object;
    for part in parents {
        table = table.get(*part)?.as_object()?;
    }
    table.get(*last)
}

/// Puts `value` at `path` in `object` (making the tables on the way), or
/// removes what is there when `value` is `None`.
pub(crate) fn set_at(object: &mut Map<String, Value>, path: &[&str], value: Option<Value>) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut table = object;
    for part in parents {
        if value.is_none() && !table.contains_key(*part) {
            return;
        }
        let entry = table
            .entry((*part).to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        let Value::Object(inner) = entry else {
            return;
        };
        table = inner;
    }
    match value {
        Some(value) => {
            table.insert((*last).to_owned(), value);
        }
        None => {
            table.remove(*last);
        }
    }
}

/// The body `PUT /admin/config` would take for `config`.
pub(crate) fn body_of(config: &Map<String, Value>) -> Vec<u8> {
    serde_json::to_vec(&json!({ "config": config })).unwrap_or_default()
}

/// What a resource write asks for (E-1.2, E-1.4): as `PUT /admin/config`,
/// but an import is only that route's (E-1.21).
///
/// # Errors
///
/// 400 `malformed_request` for any `?import=`, or a flag that is not
/// `true` or `false`; the revision's refusals (E-1.2).
pub(crate) fn asked(parts: &Parts) -> Result<Asked, ApiError> {
    let query = parts.uri.query().unwrap_or_default();
    if crate::auth::query_value(query, "import").is_some() {
        return Err(ApiError::malformed(
            "import is taken only by PUT /admin/config",
        ));
    }
    dry_run::asked(parts)
}

/// The body `bytes` as a JSON object (E-1.6).
///
/// # Errors
///
/// 400 `malformed_request` when it is not JSON or not an object.
pub(crate) fn object_body(bytes: &[u8], what: &str) -> Result<Map<String, Value>, ApiError> {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err(ApiError::malformed(format!(
            "the body must be a JSON object of {what}"
        ))),
        Err(error) => Err(ApiError::malformed(format!(
            "the body is not JSON: {error}"
        ))),
    }
}

#[cfg(test)]
#[path = "resources-tests.rs"]
mod tests;
