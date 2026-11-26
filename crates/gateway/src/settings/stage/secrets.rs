//! The keys in a staged edit (S-2.7, S-2.13): the Hugging Face token
//! (`hf.token`), the web search's key (`tools.web_search.api_key`) and each
//! connection's key (`endpoint.<id>.api_key`), as `GET /admin/config` shows
//! them and a program sends them back.
//!
//! - `"***"` keeps the current key. "Current" is the staged edit when one
//!   is staged (`gateway.toml.next` with the keys staged with it), else the
//!   file on disk with the saved keys: the file's value there (kept as
//!   written), else the saved key, kept as it is, even one that must be
//!   entered again (S-2.14; PLAN-26.md's note for 26d). With none, or when
//!   the connection or web search section is not in the current settings
//!   at all (a saved key left behind by a hand edit is never handed on),
//!   it is a problem: `<setting>: there is no saved key to keep`.
//! - Text holding a `${NAME}` reference (a lone one, or inside other text:
//!   `sk-${X}`) is written to the file as written (only text the current
//!   settings already hold there: `super::references` refuses any other,
//!   and it is left out of the document too; D-147, OVERNIGHT-DECISIONS.md
//!   485).
//! - Other text is a new key: saved encrypted in the staged store, and the
//!   file gets no value for it. Blank text is written as it is, and counts
//!   as no key.
//! - Left out or `null`: removed, from the file and the store.
//! - A connection, or the web search (the conductor's decision), whose
//!   `base_url` differs from the current one loses its key unless new text
//!   comes with it: `"***"` and a reference keep nothing across the change.
//! - A section the file on disk does not have that would be staged empty
//!   (it only held a saved key, as `GET /admin/config` shows one) is left
//!   out, so a read sent back unchanged stages nothing.
//!
//! The staged store is the whole store as it will be after the apply:
//! saved keys of settings the edit no longer has (a connection removed)
//! are dropped; the Gateway's own key and entries for settings this
//! Gateway does not know are kept as they are.

use std::fmt;
use std::sync::OnceLock;

use serde_json::{Map, Value};
use toml::{Table, Value as Toml};

use super::references::names_a_variable;
use crate::settings::problem::{Place, Problem, Problems};
use crate::settings::store::{HF_TOKEN, OWN_KEY, Raw};
use crate::settings::view::config::{json, label};
use crate::settings::view::secrets::STARS;

/// The setting of the web search's key (S-23.8).
const SEARCH_KEY: &str = "tools.web_search.api_key";

/// How to fix `"***"` with no key to keep (E-1.5).
const NO_KEY_HINT: &str = "Send the key itself, or leave the setting out to have none.";

/// A key of the staged store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
    /// An entry kept as it is written.
    Kept(Raw),
    /// A new key for a setting, to be encrypted when staged. The text is
    /// never shown by `Debug`.
    New(String, Typed),
}

/// A key's text typed in a staged edit. Never shown by `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Typed(pub(crate) String);

impl fmt::Debug for Typed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Typed(<redacted>)")
    }
}

/// What the keys are now.
pub(crate) struct Current<'a> {
    /// `gateway.toml` as it is on disk now, as written.
    pub(crate) disk: &'a Table,
    /// The saved keys as applied.
    pub(crate) applied: &'a [Raw],
    /// The staged store, when keys are staged with the staged file.
    pub(crate) staged: Option<&'a [Raw]>,
    /// The staged `gateway.toml.next`, when an edit is staged.
    pub(crate) staged_file: Option<&'a Table>,
}

/// The staged edit's keys.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// The staged store, in order.
    pub(crate) keys: Vec<Key>,
    /// The problems found (`"***"` with no key to keep).
    pub(crate) problems: Problems,
    /// Whether new text was given for the Hugging Face token.
    pub(crate) new_hf_token: bool,
    /// For an import, the settings whose `"***"` had no key to keep,
    /// staged without one (E-1.21).
    pub(crate) missing: Vec<String>,
}

/// One place a key may be in the document.
struct Slot<'a> {
    /// Its setting.
    setting: String,
    /// Where it is in the document sent (E-1.5).
    place: Place,
    /// The object holding it, sent.
    parent: &'a mut Map<String, Value>,
    /// The key's name there.
    key: &'static str,
    /// The current settings' value at the same place.
    current: Option<&'a Toml>,
    /// Whether the connection or section is in the current settings (always
    /// for the Hugging Face token).
    placed: bool,
    /// Whether its address differs from the current one.
    moved: bool,
    /// Whether the file on disk has it at the address sent (always for the
    /// Hugging Face token): an applied saved key is for that address.
    applied_here: bool,
}

/// The address (`base_url`) of `entry` as JSON, as [`address_sent`] makes
/// it comparable.
pub(super) fn address(entry: &Table) -> Option<Value> {
    let value = entry
        .get("base_url")
        .map(|value| json(value, &|t| t.to_owned()));
    address_sent(value.as_ref())
}

/// The address `value` sent as compared with the current one: text with
/// spaces around it and a trailing `/` removed (S-16.1, as the connect
/// route compares them, S-16.27), so only that is no change of address;
/// anything else as it is.
pub(super) fn address_sent(value: Option<&Value>) -> Option<Value> {
    value.map(|value| match value {
        Value::String(text) => Value::String(text.trim().trim_end_matches('/').to_owned()),
        other => other.clone(),
    })
}

/// The entries of the array of tables `name` in `table`, each with its
/// label (as `GET /admin/config` names them).
pub(super) fn labelled<'a>(table: &'a Table, name: &str) -> Vec<(String, &'a Table)> {
    table
        .get(name)
        .and_then(Toml::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, item)| {
            let entry = item.as_table()?;
            let named = label(
                entry.get("id").and_then(Toml::as_str),
                entry.get("name").and_then(Toml::as_str),
                index,
            );
            Some((named, entry))
        })
        .collect()
}

/// The table at `path` in `table`.
fn table_at<'a>(table: &'a Table, path: &[&str]) -> Option<&'a Table> {
    path.iter()
        .try_fold(table, |table, part| table.get(*part)?.as_table())
}

/// The slot for `key` in `parent`, whose current entry is `entry` and
/// entry on disk `on_disk` (with an address to compare when `addressed`).
fn slot<'a>(
    (setting, place): (String, Place),
    parent: &'a mut Map<String, Value>,
    key: &'static str,
    (entry, on_disk): (Option<&'a Table>, Option<&Table>),
    addressed: bool,
) -> Slot<'a> {
    let sent = address_sent(parent.get("base_url"));
    Slot {
        setting,
        place,
        current: entry.and_then(|entry| entry.get(key)),
        placed: entry.is_some(),
        moved: addressed && entry.is_some_and(|entry| address(entry) != sent),
        applied_here: !addressed || on_disk.is_some_and(|entry| address(entry) == sent),
        parent,
        key,
    }
}

/// An empty table, for the Hugging Face token's place when the current
/// settings have no `[hf]`.
fn no_table() -> &'static Table {
    static EMPTY: OnceLock<Table> = OnceLock::new();
    EMPTY.get_or_init(Table::new)
}

/// Every place a key may be in `config`, compared with the current
/// settings `current` and the file on disk `disk`.
fn slots<'a>(
    config: &'a mut Map<String, Value>,
    current: &'a Table,
    disk: &Table,
) -> Vec<Slot<'a>> {
    let mut found = Vec::new();
    let mut endpoints = None;
    let mut hf = None;
    let mut tools = None;
    for (name, value) in config.iter_mut() {
        match name.as_str() {
            "hf" => hf = value.as_object_mut(),
            "tools" => tools = value.as_object_mut(),
            "endpoint" => endpoints = value.as_array_mut(),
            _ => {}
        }
    }
    if let Some(parent) = hf {
        // The token has no address: its place is always there.
        let entry = table_at(current, &["hf"]).unwrap_or_else(|| no_table());
        found.push(slot(
            (HF_TOKEN.to_owned(), Place::key(&["hf", "token"])),
            parent,
            "token",
            (Some(entry), None),
            false,
        ));
    }
    if let Some(parent) = tools
        .and_then(|tools| tools.get_mut("web_search"))
        .and_then(Value::as_object_mut)
    {
        let entry = table_at(current, &["tools", "web_search"]);
        let on_disk = table_at(disk, &["tools", "web_search"]);
        let place = (entry, on_disk);
        let named = (SEARCH_KEY.to_owned(), Place::setting(SEARCH_KEY));
        found.push(slot(named, parent, "api_key", place, true));
    }
    let entries = labelled(current, "endpoint");
    let on_disk = labelled(disk, "endpoint");
    for (index, item) in endpoints.into_iter().flatten().enumerate() {
        let Some(parent) = item.as_object_mut() else {
            continue;
        };
        let named = label(
            parent.get("id").and_then(Value::as_str),
            parent.get("name").and_then(Value::as_str),
            index,
        );
        let entry = entries
            .iter()
            .find(|(had, _)| *had == named)
            .map(|(_, entry)| *entry);
        let disk_entry = on_disk
            .iter()
            .find(|(had, _)| *had == named)
            .map(|(_, entry)| *entry);
        let setting = (
            format!("endpoint.{named}.api_key"),
            Place::item("endpoint", index).then("api_key"),
        );
        found.push(slot(setting, parent, "api_key", (entry, disk_entry), true));
    }
    found
}

/// The saved key of `setting` in `keys`, the last when there are several.
fn find<'a>(keys: &'a [Raw], setting: &str) -> Option<&'a Raw> {
    keys.iter().rev().find(|raw| raw.setting() == setting)
}

/// Whether `setting` is a key this Gateway knows a place for in the
/// document (so a staged edit without that place removes it).
fn has_place(setting: &str) -> bool {
    setting == HF_TOKEN
        || setting == SEARCH_KEY
        || setting
            .strip_prefix("endpoint.")
            .is_some_and(|rest| rest.ends_with(".api_key"))
}

/// The key `"***"` keeps in `slot`, with `keys` the current saved keys;
/// the document is changed so the staged file keeps the current file's
/// value as written, or gets none. A problem when there is none to keep.
/// For an import (`missing` given), none to keep is no problem: the setting
/// is named in `missing` and staged without a key (E-1.21).
fn keep(
    slot: &mut Slot<'_>,
    keys: &[Raw],
    problems: &mut Problems,
    missing: Option<&mut Vec<String>>,
) -> Option<Key> {
    if slot.moved {
        // A new address: nothing is kept, and that is no problem; the key
        // shows as missing until it is entered again; an import lists it
        // (E-1.21: every key staged without a value).
        slot.parent.remove(slot.key);
        if let Some(missing) = missing {
            missing.push(slot.setting.clone());
        }
        return None;
    }
    let saved = find(keys, &slot.setting).cloned().map(Key::Kept);
    let written = slot
        .current
        .filter(|value| value.as_str().is_some_and(|text| !text.is_empty()));
    if let Some(value) = written {
        let value = json(value, &|t| t.to_owned());
        slot.parent.insert(slot.key.to_owned(), value);
        return saved;
    }
    slot.parent.remove(slot.key);
    if saved.is_none() || !slot.placed {
        if let Some(missing) = missing {
            missing.push(slot.setting.clone());
            return None;
        }
        problems.add(
            Problem::at(
                slot.place.clone(),
                format!("{}: there is no saved key to keep", slot.setting),
            )
            .hinted(NO_KEY_HINT),
        );
        return None;
    }
    saved
}

/// Removes from `config` each section the file on disk `disk` lacks that
/// is left empty: `[hf]`, `[tools.web_search]`, then `[tools]`.
fn drop_empty(config: &mut Map<String, Value>, disk: &Table) {
    let empty = |value: Option<&Value>| value.and_then(Value::as_object).is_some_and(Map::is_empty);
    if empty(config.get("hf")) && !disk.contains_key("hf") {
        config.remove("hf");
    }
    if let Some(tools) = config.get_mut("tools").and_then(Value::as_object_mut)
        && empty(tools.get("web_search"))
        && table_at(disk, &["tools", "web_search"]).is_none()
    {
        tools.remove("web_search");
    }
    if empty(config.get("tools")) && !disk.contains_key("tools") {
        config.remove("tools");
    }
}

/// Works out the keys of a staged edit from `config` (the document sent),
/// changing it into what the staged file holds: a new key or a kept saved
/// key leaves the file with no value; a kept file value is set back to the
/// value as written, so the file's own value is kept.
#[cfg(test)]
pub(crate) fn plan(config: &mut Map<String, Value>, current: &Current<'_>) -> Plan {
    plan_as(config, current, false)
}

/// The keys of a staged edit, worked out as the module says; for an import
/// (E-1.21) when `import`: `"***"` with no key to
/// keep is then no problem but a key staged without a value, named in
/// [`Plan::missing`].
pub(crate) fn plan_as(
    config: &mut Map<String, Value>,
    current: &Current<'_>,
    import: bool,
) -> Plan {
    let mut plan = Plan::default();
    // The current settings: the staged edit when one is staged.
    let file = current.staged_file.unwrap_or(current.disk);
    let keys = match current.staged_file {
        Some(_) => current.staged.unwrap_or(current.applied),
        None => current.applied,
    };
    // A staged file whose staged keys are missing, unpaired or unreadable:
    // the applied keys stand in, each only for the address it was applied
    // with (the file on disk's).
    let applied_only = current.staged_file.is_some() && current.staged.is_none();
    // The decision for each setting with a place: its key in the staged
    // store, if any.
    let mut decided: Vec<(String, Option<Key>)> = Vec::new();
    for mut slot in slots(config, file, current.disk) {
        let keys = if applied_only && !slot.applied_here {
            &[]
        } else {
            keys
        };
        let sent = slot.parent.get(slot.key).cloned();
        let key = match sent {
            Some(Value::String(text)) if text == STARS => {
                let missing = import.then_some(&mut plan.missing);
                keep(&mut slot, keys, &mut plan.problems, missing)
            }
            Some(Value::String(text)) if names_a_variable(&text) => {
                let same = slot.current.and_then(Toml::as_str) == Some(text.as_str());
                if same && !slot.moved {
                    find(keys, &slot.setting).cloned().map(Key::Kept)
                } else {
                    // Moved, or new (`super::references` refuses it): never
                    // written, whatever else checks it.
                    slot.parent.remove(slot.key);
                    None
                }
            }
            Some(Value::String(text)) if text.trim().is_empty() => None,
            Some(Value::String(text)) => {
                slot.parent.remove(slot.key);
                plan.new_hf_token |= slot.setting == HF_TOKEN;
                Some(Key::New(slot.setting.clone(), Typed(text)))
            }
            None | Some(Value::Null) => {
                slot.parent.remove(slot.key);
                None
            }
            // Not text: the checks refuse it (S-2.4).
            Some(_) => None,
        };
        decided.retain(|(setting, _)| *setting != slot.setting);
        decided.push((slot.setting, key));
    }
    drop_empty(config, current.disk);
    // The current store's order first, then the keys new to it.
    for raw in keys {
        match decided
            .iter_mut()
            .find(|(setting, _)| setting == raw.setting())
        {
            Some((_, key)) => plan.keys.extend(key.take()),
            None if raw.setting() == OWN_KEY || !has_place(raw.setting()) => {
                plan.keys.push(Key::Kept(raw.clone()));
            }
            None => {}
        }
    }
    plan.keys
        .extend(decided.into_iter().filter_map(|(_, key)| key));
    plan
}

#[cfg(test)]
#[path = "secrets-tests.rs"]
mod tests;
