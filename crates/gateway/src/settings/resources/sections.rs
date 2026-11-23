//! The settings sections (E-1.7): `server`, `timeouts`, `local`,
//! `downloads`, `hf`, `ui`, `stt` and `tools.web_search`, each read with
//! every setting's entry as `GET /admin/config` gives it (S-2.6), plus the
//! staged value when a staged edit changes it, and changed whole (`PUT`:
//! a setting left out returns to its default, except the settings only a
//! hand edit changes, S-2.11, which keep their value on disk) or in part
//! (`PATCH`, a merge patch). The routes are [`super::routes`].

use std::collections::BTreeMap;

use axum::http::StatusCode;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::{at, merge_patch, set_at};
use crate::http::error::{ApiError, ErrorType};
use crate::settings::stage::review::rows::Change;
use crate::settings::view::entries::{Entry, SETTINGS, any_json};

/// The sections, in S-2.21 to S-2.31's order (E-1.7).
pub(crate) const SECTIONS: &[&str] = &[
    "server",
    "timeouts",
    "local",
    "downloads",
    "hf",
    "ui",
    "stt",
    "tools.web_search",
];

/// The section named `name`.
///
/// # Errors
///
/// 404 `settings_section_not_found`, listing the sections (E-1.7).
pub(crate) fn known(name: &str) -> Result<&'static str, ApiError> {
    SECTIONS
        .iter()
        .find(|section| **section == name)
        .copied()
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                ErrorType::InvalidRequest,
                "settings_section_not_found",
                format!(
                    "there is no settings section {name:?}: the sections are {}",
                    SECTIONS.join(", ")
                ),
            )
            .structured()
        })
}

/// Where `section` is in a document `PUT /admin/config` takes: the
/// pointer its problems have there (E-1.5).
pub(crate) fn pointer(section: &str) -> String {
    format!("/config/{}", section.replace('.', "/"))
}

/// `section` as a path into the settings.
fn path(section: &str) -> Vec<&str> {
    section.split('.').collect()
}

/// Puts `object` as `section` in `doc`; a section the settings lack is
/// not added empty.
fn put(doc: &mut Map<String, Value>, section: &str, object: Map<String, Value>, had: bool) {
    if object.is_empty() && !had {
        return;
    }
    set_at(doc, &path(section), Some(Value::Object(object)));
}

/// `doc` with `section` replaced by `sent` (`PUT`, E-1.7): a setting left
/// out is removed, except those only a hand edit changes (S-2.11), which
/// keep the value `doc` has.
pub(crate) fn replace(doc: &mut Map<String, Value>, section: &str, mut sent: Map<String, Value>) {
    let before = at(doc, &path(section)).and_then(Value::as_object).cloned();
    let prefix = format!("{section}.");
    if let Some(before) = &before {
        let kept = SETTINGS
            .iter()
            .filter(|setting| setting.hand_edit)
            .filter_map(|setting| setting.name.strip_prefix(&prefix));
        for key in kept {
            if let (false, Some(value)) = (sent.contains_key(key), before.get(key)) {
                sent.insert(key.to_owned(), value.clone());
            }
        }
    }
    put(doc, section, sent, before.is_some());
}

/// `doc` with the merge patch `patch` applied to `section` (`PATCH`,
/// E-1.6).
pub(crate) fn patch(doc: &mut Map<String, Value>, section: &str, patch: &Value) {
    let before = at(doc, &path(section)).cloned();
    let mut value = before.clone().unwrap_or_else(|| Value::Object(Map::new()));
    merge_patch(&mut value, patch);
    match value {
        Value::Object(object) => put(doc, section, object, before.is_some()),
        other => set_at(doc, &path(section), Some(other)),
    }
}

/// One setting of a section (E-1.7): its entry as `GET /admin/config`
/// gives it, and its staged value when a staged edit changes it.
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "SectionSetting")]
pub(crate) struct SectionEntry {
    /// The entry (S-2.6).
    #[serde(flatten)]
    entry: Entry,
    /// The staged value, present only when a staged edit changes it: null
    /// when the edit leaves it out (back to its default); a key only as
    /// "***" or null.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(schema_with = "any_json")]
    staged: Option<Value>,
}

/// The settings of `section` among `settings` (every entry by
/// `<section>.<key>`), each by its key, with its staged value from the
/// review's `rows` (S-2.8).
pub(crate) fn entries(
    section: &str,
    settings: &BTreeMap<String, Entry>,
    rows: &[Change],
) -> BTreeMap<String, SectionEntry> {
    let prefix = format!("{section}.");
    settings
        .iter()
        .filter_map(|(name, entry)| {
            let key = name.strip_prefix(&prefix)?;
            let staged = rows
                .iter()
                .find(|row| row.path == *name)
                .map(|row| row.pending.clone());
            Some((
                key.to_owned(),
                SectionEntry {
                    entry: entry.clone(),
                    staged,
                },
            ))
        })
        .collect()
}

#[cfg(test)]
#[path = "sections-tests.rs"]
mod tests;
