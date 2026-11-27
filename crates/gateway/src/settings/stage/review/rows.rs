//! The rows of `GET /admin/config-pending` (S-2.8): one per changed
//! setting or entry, `{"path", "running", "pending", "applies"}`. A section's
//! setting is named `<section>.<key>` (`local.max_loaded_models`,
//! `tools.web_search.api_key`); an entry of an array of tables added or
//! removed is named `<section>.<label>` (`endpoint.openai`), and a changed
//! key of an entry `<section>.<label>.<key>` (`local_model.m.context`),
//! the label being the entry's `id`, else its `name`, else its place.
//! `running` is the value in effect (null for something added), `pending`
//! the staged one (null for something removed). A key's row has
//! `"secret": true` and shows its values only as `"***"` or null; a key
//! inside a whole entry shows as `"***"` too, and so does each value of
//! `[[endpoint]] headers` and of a model's `env` (OVERNIGHT-DECISIONS.md
//! 397), compared as written so a changed one still has its row.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::by::By;
use crate::settings::view::config::{holds_keys, label};
use crate::settings::view::entries::{Applies, Entry, SETTINGS, any_json};
use crate::settings::view::secrets::STARS;

/// The top-level names that are arrays of tables.
const ENTRIES: &[&str] = &[
    "dominion",
    "endpoint",
    "model",
    "local_model",
    "alias",
    "stt_model",
    "profile",
];

/// One change a staged edit makes (S-2.8).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[schemars(rename = "StagedChange")]
pub(crate) struct Change {
    /// The setting or entry changed.
    pub(crate) path: String,
    /// The value in effect; null for something added.
    #[schemars(schema_with = "any_json")]
    pub(crate) running: Value,
    /// The staged value; null for something removed.
    #[schemars(schema_with = "any_json")]
    pub(crate) pending: Value,
    /// When the change would take effect.
    pub(crate) applies: Applies,
    /// Present and true for a key, whose values show only as "***" or
    /// null.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) secret: bool,
    /// Who last staged this change (E-1.15); null for an edit staged
    /// before the Gateway kept it.
    pub(crate) staged_by: Option<By>,
    /// Whether it takes effect only at the next start (E-1.15).
    pub(crate) restart_required: bool,
    /// Whether it needs a key not entered yet once applied (E-1.15,
    /// E-3.5): false until connections' keys are checked (feature 29).
    pub(crate) needs_secret: bool,
    /// `path` piece by piece, an entry's label one piece even when it
    /// holds a dot: what tells changes apart (E-1.15).
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) segments: Vec<String>,
}

impl Change {
    /// The change at `path` from `running` to `pending`, taking effect as
    /// `applies` says; `secret` for a key; each dot in `path` separates
    /// two pieces (tests).
    #[cfg(test)]
    pub(crate) fn new(path: &str, values: (Value, Value), applies: Applies, secret: bool) -> Self {
        let segments = path.split('.').map(str::to_owned).collect();
        Self::at(segments, values, applies, secret)
    }

    /// The change at the path of `segments` from `running` to `pending`,
    /// taking effect as `applies` says; `secret` for a key. Who staged it
    /// is filled in by the review.
    pub(crate) fn at(
        segments: Vec<String>,
        (running, pending): (Value, Value),
        applies: Applies,
        secret: bool,
    ) -> Self {
        Self {
            path: segments.join("."),
            segments,
            running,
            pending,
            applies,
            secret,
            staged_by: None,
            restart_required: applies == Applies::NextStart,
            needs_secret: false,
        }
    }

    /// Whether it takes effect only at the next start.
    pub(crate) fn needs_restart(&self) -> bool {
        self.applies == Applies::NextStart
    }
}

/// What the rows are worked out with.
pub(crate) struct Context<'a> {
    /// Each setting's entry, with its value in effect.
    pub(crate) settings: &'a BTreeMap<String, Entry>,
    /// The profile running.
    pub(crate) running_profile: Option<&'a str>,
}

/// Whether `key` holds a key (S-2.12).
fn is_key(key: &str) -> bool {
    matches!(key, "api_key" | "token")
}

/// A key's value as a row shows it: `"***"` when it has one, else null.
fn key_shown(value: Option<&Value>) -> Value {
    match value {
        Some(Value::String(text)) if text.is_empty() => Value::Null,
        Some(Value::Null) | None => Value::Null,
        Some(_) => Value::String(STARS.to_owned()),
    }
}

/// A table of keys (`headers`, `env`) as a row shows it: each value
/// `"***"` or null, its names as written (OVERNIGHT-DECISIONS.md 397).
fn keys_shown(value: &Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .iter()
                .map(|(name, item)| (name.clone(), key_shown(Some(item))))
                .collect(),
        ),
        other => key_shown(Some(other)),
    }
}

/// `value` with every key in it shown as `"***"` (or null).
fn scrubbed(value: &Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .iter()
                .map(|(key, item)| {
                    let shown = if is_key(key) {
                        key_shown(Some(item))
                    } else if holds_keys(key) {
                        keys_shown(item)
                    } else {
                        scrubbed(item)
                    };
                    (key.clone(), shown)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(scrubbed).collect()),
        other => other.clone(),
    }
}

/// The keys of a `[[local_model]]` entry that are not load settings
/// (S-11.1): a change takes effect at apply, in the model list at once;
/// so do the sampling defaults, `default_*` (S-2.26). `source` changes
/// the model file, so it takes effect at the next load (the conductor's
/// decision, 13.6 review).
const NOT_LOAD_SETTINGS: &[&str] = &[
    "name",
    "kind",
    "description",
    "thinking",
    "max_output",
    "parallel_tool_calls",
    "sha256",
    "vram_gb",
    "dominion",
];

/// Whether `key` of a `[[local_model]]` entry is a load setting.
fn is_load_setting(key: &str) -> bool {
    !NOT_LOAD_SETTINGS.contains(&key) && !key.starts_with("default_")
}

/// When a change to the section setting `path` takes effect: its entry's
/// words (S-2.6), or the next start for a setting this build does not yet
/// take while running ([`crate::settings::live::NOT_YET_LIVE`]); speech
/// settings at the next start, web search and the keys with no effect at
/// apply, anything else at the next start.
fn section_applies(path: &str) -> Applies {
    if crate::settings::live::not_yet_live(path) {
        return Applies::NextStart;
    }
    if let Some(setting) = SETTINGS.iter().find(|setting| setting.name == path) {
        return setting.applies();
    }
    if path.starts_with("tools.") || path.starts_with("workshop.") {
        Applies::Apply
    } else {
        Applies::NextStart
    }
}

/// When a change to an entry of `section` labelled `label` takes effect,
/// for its `key` (or the whole entry): S-2.26, S-2.27 and S-2.9 step 4.
fn entry_applies(section: &str, label: &str, key: Option<&str>, context: &Context<'_>) -> Applies {
    if section == "profile" && context.running_profile == Some(label) {
        return Applies::NextStart;
    }
    entry_key_applies(section, key)
}

/// When a change to `key` (or the whole entry) of any entry of `section`
/// takes effect: S-2.26, S-2.27, S-2.9 step 4 and S-11.24; a change to the
/// running profile waits for the next start ([`entry_applies`]). The
/// settings schema shows it as each entry key's `x-applies` (E-2.3,
/// decision 517).
pub(crate) fn entry_key_applies(section: &str, key: Option<&str>) -> Applies {
    match (section, key) {
        ("local_model", Some("env")) => Applies::NextStart,
        ("local_model", Some(key)) if is_load_setting(key) => Applies::NextLoad,
        ("local_model" | "endpoint" | "model" | "alias" | "dominion" | "profile", _) => {
            Applies::Apply
        }
        _ => Applies::NextStart,
    }
}

/// Adds the row for the path of `segments`, a change from `running` to
/// `pending`; a key (`secret`) shows only as `"***"` or null.
fn row(
    rows: &mut Vec<Change>,
    segments: Vec<String>,
    (running, pending): (Option<&Value>, Option<&Value>),
    applies: Applies,
    secret: bool,
) {
    let (running, pending) = if secret {
        (key_shown(running), key_shown(pending))
    } else {
        let shown = |value: Option<&Value>| value.map_or(Value::Null, scrubbed);
        (shown(running), shown(pending))
    };
    rows.push(Change::at(segments, (running, pending), applies, secret));
}

/// The names in `a`, then those only in `b`.
fn union<'a>(a: &'a Map<String, Value>, b: &'a Map<String, Value>) -> Vec<&'a String> {
    a.keys()
        .chain(b.keys().filter(|key| !a.contains_key(*key)))
        .collect()
}

/// `value` as an object, empty when it is none.
fn inner(value: Option<&Value>) -> &Map<String, Value> {
    value.and_then(Value::as_object).unwrap_or_else(|| empty())
}

/// An empty object, for a side that has none.
fn empty() -> &'static Map<String, Value> {
    static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
    EMPTY.get_or_init(Map::new)
}

/// The pieces `pieces`, owned.
fn owned(pieces: &[&str]) -> Vec<String> {
    pieces.iter().map(|piece| (*piece).to_owned()).collect()
}

/// The rows of the section (or table in one) at `at`, from `running` and
/// `pending`; the value in effect of a setting comes from `context`.
fn section(
    rows: &mut Vec<Change>,
    at: &[String],
    (running, pending): (&Map<String, Value>, &Map<String, Value>),
    context: &Context<'_>,
) {
    for key in union(running, pending) {
        let mut segments = at.to_vec();
        segments.push(key.clone());
        let name = segments.join(".");
        let (had, has) = (running.get(key), pending.get(key));
        if had.is_none_or(Value::is_object) && has.is_none_or(Value::is_object) {
            section(rows, &segments, (inner(had), inner(has)), context);
            continue;
        }
        if had == has {
            continue;
        }
        // Shown with the value in effect, which a hand edit after the
        // start may make differ from the file as written.
        let in_effect = context
            .settings
            .get(&name)
            .and_then(|entry| entry.value.as_ref());
        let running = in_effect.or(had);
        // A value in a table of keys, or such a table hand-written as
        // something else, is a key too.
        let secret = is_key(key) || segments.iter().any(|piece| holds_keys(piece));
        row(
            rows,
            segments,
            (running, has),
            section_applies(&name),
            secret,
        );
    }
}

/// The entries of `value` (a list of objects), each with its label.
fn labelled(value: Option<&Value>) -> Vec<(String, &Map<String, Value>)> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, item)| {
            let entry = item.as_object()?;
            let named = label(
                entry.get("id").and_then(Value::as_str),
                entry.get("name").and_then(Value::as_str),
                index,
            );
            Some((named, entry))
        })
        .collect()
}

/// The rows of the array of tables `name`.
fn entries(
    rows: &mut Vec<Change>,
    name: &str,
    (running, pending): (Option<&Value>, Option<&Value>),
    context: &Context<'_>,
) {
    let (before, after) = (labelled(running), labelled(pending));
    for (named, had) in &before {
        let Some((_, has)) = after.iter().find(|(label, _)| label == named) else {
            let applies = entry_applies(name, named, None, context);
            let had = Value::Object((*had).clone());
            let path = owned(&[name, named]);
            row(rows, path, (Some(&had), None), applies, false);
            continue;
        };
        for key in union(had, has) {
            if had.get(key) == has.get(key) {
                continue;
            }
            let applies = entry_applies(name, named, Some(key), context);
            let path = owned(&[name, named, key]);
            if holds_keys(key) {
                // A key's row: each value "***" or null, names kept.
                let shown = |value: Option<&Value>| value.map_or(Value::Null, keys_shown);
                let values = (shown(had.get(key)), shown(has.get(key)));
                rows.push(Change::at(path, values, applies, true));
                continue;
            }
            let values = (had.get(key), has.get(key));
            row(rows, path, values, applies, is_key(key));
        }
    }
    for (named, has) in &after {
        if !before.iter().any(|(label, _)| label == named) {
            let applies = entry_applies(name, named, None, context);
            let has = Value::Object((*has).clone());
            row(
                rows,
                owned(&[name, named]),
                (None, Some(&has)),
                applies,
                false,
            );
        }
    }
}

/// Every change from `running` (the file running, with saved keys) to
/// `pending` (the staged one), both as `GET /admin/config` shows them, a
/// saved key's text telling two saves apart.
pub(crate) fn changes(
    running: &Map<String, Value>,
    pending: &Map<String, Value>,
    context: &Context<'_>,
) -> Vec<Change> {
    let mut rows = Vec::new();
    for key in union(running, pending) {
        let (had, has) = (running.get(key), pending.get(key));
        if ENTRIES.contains(&key.as_str()) {
            entries(&mut rows, key, (had, has), context);
        } else if had.is_none_or(Value::is_object) && has.is_none_or(Value::is_object) {
            let at = [key.clone()];
            section(&mut rows, &at, (inner(had), inner(has)), context);
        } else if had != has {
            row(
                &mut rows,
                vec![key.clone()],
                (had, has),
                section_applies(key),
                holds_keys(key),
            );
        }
    }
    rows
}

#[cfg(test)]
#[path = "rows-tests.rs"]
mod tests;
