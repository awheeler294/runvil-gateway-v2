//! Local model entries (E-1.8; feature 37a, part 37a-f): the
//! `[[local_model]]` entries read and changed one at a time, on the
//! settings as a resource route changes them ([`super::current`]: the
//! staged edit, else `gateway.toml`, as `GET /admin/config` shows them).
//!
//! - `POST` adds an entry at the end; a name already used by any model
//!   entry (`[[local_model]]`, `[[model]]` or `[[stt_model]]`, exactly as
//!   written) is 409 `local_model_exists`. A model found on disk with no
//!   entry (named exactly) gets S-2.7's three defaults unless they are
//!   sent, and its `source` when none is ([`OnDisk`]).
//! - `PUT` replaces one entry whole, `PATCH` merges a patch into it
//!   (RFC 7396). A name in the body other than the entry's is 400: an entry
//!   is never renamed. A `PUT` that leaves out `env` keeps it (only a hand
//!   edit changes it, decision 417).
//! - `DELETE` removes the entry, its name from every profile's `models`
//!   and every alias pointing at it (its `model` matched exactly, spaces
//!   trimmed, S-9.12); anything else it would leave broken is refused by
//!   the normal checks. A list of entries left empty goes.
//! - No such entry is 404 `local_model_not_found`.
//! - Reads list each entry with `pending`, how it differs from what runs
//!   (E-1.6); an entry gone once applied is listed last as `removed`.
//!
//! The routes are [`routes`].

use axum::http::StatusCode;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::merge_patch;
use crate::http::error::{ApiError, ErrorItem, ErrorType};
pub(crate) use crate::library::target::OnDisk;
use crate::settings::stage::review::rows::Change;

pub(crate) mod routes;

/// The settings' list of local model entries.
const SECTION: &str = "local_model";

/// The lists whose entries' names are model names (S-2.4).
const MODEL_LISTS: &[&str] = &["local_model", "model", "stt_model"];

/// How an entry differs from what runs (E-1.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(rename = "LocalModelPending")]
pub(crate) enum Pending {
    /// Not running yet: added once applied.
    Added,
    /// Running with other settings than it will have once applied.
    Changed,
    /// Running, and gone once applied.
    Removed,
}

/// One entry as the settings show it (`env` values as `"***"`, references
/// as written), with how it differs from what runs.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[schemars(rename = "LocalModelEntry")]
pub(crate) struct Item {
    /// The entry's keys (S-2.26, S-11, S-6, S-14, S-15).
    #[serde(flatten)]
    pub(crate) entry: Map<String, Value>,
    /// How it differs from what runs: added, changed, removed, or null
    /// when it runs as it is.
    pub(crate) pending: Option<Pending>,
}

/// What removing an entry removed with it (E-1.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "LocalModelRemoved")]
pub(crate) struct Removed {
    /// The entry's name.
    pub(crate) local_model: String,
    /// The profiles whose `models` named it.
    pub(crate) profiles: Vec<String>,
    /// The aliases that pointed at it, removed.
    pub(crate) aliases: Vec<String>,
}

/// 404 `local_model_not_found` for `name` (E-1.8).
pub(crate) fn not_found(name: &str) -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        ErrorType::InvalidRequest,
        "local_model_not_found",
        format!("there is no local model entry named {name:?}"),
    )
    .structured()
}

/// 409 `local_model_exists` for `name` (E-1.8).
fn exists(name: &str) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorType::InvalidRequest,
        "local_model_exists",
        format!("{name:?} is already the name of a model entry"),
    )
    .structured()
}

/// 422 `config_write_rejected` (the code of every failed check, S-2.7)
/// when the settings hold `local_model` as something other than a list
/// of entries (a hand-written `[local_model]` table): a write never drops
/// it, so it must be corrected by hand first. About the request as a whole
/// (pointer `""`): the problem is in the file, not in the body.
fn list_of(doc: &Map<String, Value>) -> Result<(), ApiError> {
    match doc.get(SECTION) {
        None | Some(Value::Array(_)) => Ok(()),
        Some(_) => Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorType::InvalidRequest,
            "config_write_rejected",
            "local_model: a list of entries, each written [[local_model]]; gateway.toml has something else there, so correct it by hand first",
        )
        .structured()),
    }
}

/// 400 `malformed_request` about the body's `name`.
fn bad_name(message: String) -> ApiError {
    ApiError::malformed(message.clone()).with_errors(vec![ErrorItem::new(
        "/name".to_owned(),
        message,
        None,
    )])
}

/// The entry's name, when it has one.
fn name_of(entry: &Map<String, Value>) -> Option<&str> {
    entry.get("name").and_then(Value::as_str)
}

/// The entries of the list `section` in `doc`.
fn entries<'a>(doc: &'a Map<String, Value>, section: &str) -> Vec<&'a Map<String, Value>> {
    doc.get(section)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .collect()
}

/// Where the local model entry `name` is in `doc`'s list (its place, as a
/// refusal's pointer gives it).
fn index_of(doc: &Map<String, Value>, name: &str) -> Option<usize> {
    doc.get(SECTION)?
        .as_array()?
        .iter()
        .position(|entry| entry.as_object().and_then(name_of) == Some(name))
}

/// The local model entry `name` of `doc`, and where it is.
fn entry_mut<'a>(
    doc: &'a mut Map<String, Value>,
    name: &str,
) -> Result<(usize, &'a mut Value), ApiError> {
    list_of(doc)?;
    let at = index_of(doc, name).ok_or_else(|| not_found(name))?;
    let entry = doc
        .get_mut(SECTION)
        .and_then(Value::as_array_mut)
        .and_then(|list| list.get_mut(at))
        .ok_or_else(|| not_found(name))?;
    Ok((at, entry))
}

/// Adds the entry `sent` at the end of `doc`'s local models (`POST`); a
/// model found on disk (`on_disk`) gets S-2.7's three defaults and its
/// source unless sent (null counts as not sent). Where it now is.
///
/// # Errors
///
/// 400 `malformed_request` when `sent` has no `name` text; 409
/// `local_model_exists` when a model entry has it.
pub(crate) fn add(
    doc: &mut Map<String, Value>,
    mut sent: Map<String, Value>,
    on_disk: Option<&OnDisk>,
) -> Result<usize, ApiError> {
    let Some(name) = sent.get("name").and_then(Value::as_str).map(str::to_owned) else {
        return Err(bad_name(
            "the entry needs its name as text, in name".to_owned(),
        ));
    };
    list_of(doc)?;
    let used = MODEL_LISTS.iter().any(|section| {
        entries(doc, section)
            .iter()
            .any(|entry| name_of(entry) == Some(&name))
    });
    if used {
        return Err(exists(&name));
    }
    if let Some(found) = on_disk {
        let memory = crate::settings::FIRST_RUN_MEMORY_FORMAT;
        let mut defaults = vec![
            ("context", json!(crate::library::FOUND_CONTEXT)),
            ("cache_type_k", json!(memory)),
            ("cache_type_v", json!(memory)),
        ];
        if let Some(source) = &found.source {
            defaults.insert(0, ("source", json!(source)));
        }
        for (key, value) in defaults {
            if sent.get(key).is_none_or(Value::is_null) {
                sent.insert(key.to_owned(), value);
            }
        }
    }
    let mut list = match doc.remove(SECTION) {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    };
    list.push(Value::Object(sent));
    let at = list.len() - 1;
    doc.insert(SECTION.to_owned(), Value::Array(list));
    Ok(at)
}

/// Refuses a `name` sent for the entry `name` that is not its own: an entry
/// is never renamed (decision 417). `null_is_absent` for a `PUT`, where a
/// null key is one left out.
fn same_name(sent: Option<&Value>, name: &str, null_is_absent: bool) -> Result<(), ApiError> {
    match sent {
        None => Ok(()),
        Some(Value::Null) if null_is_absent => Ok(()),
        Some(Value::String(given)) if given == name => Ok(()),
        Some(other) => Err(bad_name(format!(
            "the body names {other}, not {name:?} as ?name= does: an entry cannot be renamed; add a new one and remove this one"
        ))),
    }
}

/// Replaces the local model entry `name` of `doc` with `sent` (`PUT`): its
/// name kept, and its `env` when `sent` leaves it out. Where it is.
///
/// # Errors
///
/// 404 `local_model_not_found`; 400 `malformed_request` for another name.
pub(crate) fn replace(
    doc: &mut Map<String, Value>,
    name: &str,
    mut sent: Map<String, Value>,
) -> Result<usize, ApiError> {
    let (at, entry) = entry_mut(doc, name)?;
    same_name(sent.get("name"), name, true)?;
    sent.insert("name".to_owned(), json!(name));
    if !sent.contains_key("env")
        && let Some(env) = entry.get("env")
    {
        sent.insert("env".to_owned(), env.clone());
    }
    *entry = Value::Object(sent);
    Ok(at)
}

/// Merges `patch` into the local model entry `name` of `doc` (`PATCH`,
/// RFC 7396). Where it is.
///
/// # Errors
///
/// 404 `local_model_not_found`; 400 `malformed_request` for another name
/// (null included).
pub(crate) fn patch(
    doc: &mut Map<String, Value>,
    name: &str,
    patch: &Value,
) -> Result<usize, ApiError> {
    let (at, entry) = entry_mut(doc, name)?;
    same_name(patch.get("name"), name, false)?;
    merge_patch(entry, patch);
    Ok(at)
}

/// Removes the local model entry `name` from `doc` (`DELETE`), with its
/// name from every profile's `models` and every alias whose `model`,
/// spaces trimmed, is exactly it. A list of entries left empty goes.
///
/// # Errors
///
/// 404 `local_model_not_found`.
pub(crate) fn remove(doc: &mut Map<String, Value>, name: &str) -> Result<Removed, ApiError> {
    let (at, _) = entry_mut(doc, name)?;
    if let Some(list) = doc.get_mut(SECTION).and_then(Value::as_array_mut) {
        list.remove(at);
        if list.is_empty() {
            doc.remove(SECTION);
        }
    }
    let profiles = drop_from_profiles(doc, name);
    let mut aliases = Vec::new();
    if let Some(Value::Array(items)) = doc.get_mut("alias") {
        items.retain(|alias| {
            let points = alias.get("model").and_then(Value::as_str).map(str::trim) == Some(name);
            if points {
                let named = alias.get("name").and_then(Value::as_str);
                aliases.push(named.unwrap_or_default().trim().to_owned());
            }
            !points
        });
        if items.is_empty() {
            doc.remove("alias");
        }
    }
    Ok(Removed {
        local_model: name.to_owned(),
        profiles,
        aliases,
    })
}

/// Removes the model `name` (exactly) from every profile's `models` in
/// `doc`, for local and live transcription models (E-1.8, E-1.13): the
/// names of the profiles changed.
pub(crate) fn drop_from_profiles(doc: &mut Map<String, Value>, name: &str) -> Vec<String> {
    let mut profiles = Vec::new();
    if let Some(Value::Array(items)) = doc.get_mut("profile") {
        for profile in items.iter_mut().filter_map(Value::as_object_mut) {
            let Some(Value::Array(models)) = profile.get_mut("models") else {
                continue;
            };
            let before = models.len();
            models.retain(|model| model.as_str() != Some(name));
            if models.len() != before {
                profiles.push(name_of(profile).unwrap_or_default().to_owned());
            }
        }
    }
    profiles
}

/// How the entry `name` of the settings as they will be differs from
/// `ran`, the entries running, with the rows `rows` from what runs to them.
fn pending_of(name: Option<&str>, ran: &[&Map<String, Value>], rows: &[Change]) -> Option<Pending> {
    let name = name?;
    if !ran.iter().any(|entry| name_of(entry) == Some(name)) {
        return Some(Pending::Added);
    }
    rows.iter()
        .any(|row| {
            row.segments.len() > 2
                && row.segments.first().is_some_and(|piece| piece == SECTION)
                && row.segments.get(1).is_some_and(|piece| piece == name)
        })
        .then_some(Pending::Changed)
}

/// The local model entries of `current` (the settings as they will be) in
/// file order, each with how it differs from `running` (the settings as
/// they run, both as `GET /admin/config` shows them), given the rows
/// `rows` from one to the other; then those only `running` has, as
/// `removed` (E-1.6).
pub(crate) fn listing(
    current: &Map<String, Value>,
    running: &Map<String, Value>,
    rows: &[Change],
) -> Vec<Item> {
    let (now, ran) = (entries(current, SECTION), entries(running, SECTION));
    let mut items: Vec<Item> = now
        .iter()
        .map(|entry| Item {
            entry: (*entry).clone(),
            pending: pending_of(name_of(entry), &ran, rows),
        })
        .collect();
    let gone = ran.iter().filter(|entry| {
        let name = name_of(entry);
        name.is_some() && !now.iter().any(|kept| name_of(kept) == name)
    });
    items.extend(gone.map(|entry| Item {
        entry: (*entry).clone(),
        pending: Some(Pending::Removed),
    }));
    items
}

/// The local model entry `name`, as [`listing`] gives it, and as it runs
/// (none when it does not); an entry gone once applied can still be read.
/// `None` when neither has it.
pub(crate) fn one(
    current: &Map<String, Value>,
    running: &Map<String, Value>,
    rows: &[Change],
    name: &str,
) -> Option<(Item, Option<Map<String, Value>>)> {
    let ran = entries(running, SECTION);
    let runs = ran
        .iter()
        .find(|entry| name_of(entry) == Some(name))
        .map(|entry| (*entry).clone());
    let now = entries(current, SECTION);
    if let Some(entry) = now.iter().find(|entry| name_of(entry) == Some(name)) {
        let item = Item {
            entry: (*entry).clone(),
            pending: pending_of(Some(name), &ran, rows),
        };
        return Some((item, runs));
    }
    let runs = runs?;
    let item = Item {
        entry: runs.clone(),
        pending: Some(Pending::Removed),
    };
    Some((item, Some(runs)))
}

#[cfg(test)]
#[path = "local_models-tests.rs"]
mod tests;
