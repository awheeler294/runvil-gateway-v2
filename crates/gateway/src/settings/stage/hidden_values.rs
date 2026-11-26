//! The values of `[[endpoint]] headers` and of a model's `env` in a staged
//! edit (S-2.7; OVERNIGHT-DECISIONS.md 397). They are keys, so `GET
//! /admin/config` shows them as `"***"`, and a program that reads the
//! settings and stages them back sends `"***"`. Worked out here, before the
//! document is written over the file, so `"***"` never reaches it:
//!
//! - A header's `"***"` keeps the value the current settings (the staged
//!   edit when one is staged, else the file on disk) give that header of
//!   the same connection, only while its address (`base_url`) is the
//!   current one, as a connection's key is kept (decisions 377, 379). At
//!   another address the header is left out, which is no problem; with no
//!   value to keep (no such header, a blank one, a connection not in the
//!   current settings) it is a problem, and the header is left out.
//! - An `env` value's `"***"` keeps the value of the same model's `env`
//!   in the file on disk, the file a model's `env` is compared with (it is
//!   changed by hand only, S-11.24), so it counts as unchanged. With none
//!   to keep it stays, and that rule refuses the change.
//!
//! The staged file is checked once more for any `"***"` left
//! ([`super::star_keys`]).

use serde_json::{Map, Value};
use toml::{Table, Value as Toml};

use super::secrets::{address, address_sent, labelled};
use crate::settings::problem::{Place, Problem, Problems};
use crate::settings::view::config::label;
use crate::settings::view::secrets::STARS;

/// How to fix a header's `"***"` with no value to keep (E-1.5).
const NO_VALUE_HINT: &str = "Send the value itself, or leave the header out.";

/// Works out each `"***"` sent in `config` (the document sent) for a
/// header's value, against `current` (the staged file, else the file on
/// disk), and for a model's `env` value, against `disk` (the file on
/// disk); the problems found.
#[cfg(test)]
pub(crate) fn keep(config: &mut Map<String, Value>, current: &Table, disk: &Table) -> Problems {
    keep_as(config, current, disk, None)
}

/// The `"***"` values of headers and `env` worked out as the module says;
/// for an import (E-1.21), with `missing` given, a header's `"***"` with
/// no value to keep (none, or its connection's address changed) is no
/// problem: the header is left out and named in `missing` (decision 412).
pub(crate) fn keep_as(
    config: &mut Map<String, Value>,
    current: &Table,
    disk: &Table,
    missing: Option<&mut Vec<String>>,
) -> Problems {
    let mut problems = Problems::default();
    headers(config, current, &mut problems, missing);
    env(config, disk);
    problems
}

/// An entry sent in an array of tables: its place, its label, the entry
/// itself, and the current entry with the same label.
type Sent<'a, 'b> = (usize, String, &'a mut Map<String, Value>, Option<&'b Table>);

/// The entries of the array of tables `list` in `config`, each with its
/// place and label, and the entry of `had` with the same label.
fn entries<'a, 'b>(
    config: &'a mut Map<String, Value>,
    list: &str,
    had: &'b Table,
) -> Vec<Sent<'a, 'b>> {
    let had = labelled(had, list);
    let Some(Value::Array(items)) = config.get_mut(list) else {
        return Vec::new();
    };
    items
        .iter_mut()
        .enumerate()
        .filter_map(|(index, item)| {
            let entry = item.as_object_mut()?;
            let named = label(
                entry.get("id").and_then(Value::as_str),
                entry.get("name").and_then(Value::as_str),
                index,
            );
            let before = had
                .iter()
                .find(|(label, _)| *label == named)
                .map(|(_, table)| *table);
            Some((index, named, entry, before))
        })
        .collect()
}

/// The table `key` of `entry`, when it is one.
fn table_of<'a>(entry: Option<&'a Table>, key: &str) -> Option<&'a Table> {
    entry?.get(key)?.as_table()
}

/// The names in `values` sent as `"***"`.
fn starred(values: &Map<String, Value>) -> Vec<String> {
    values
        .iter()
        .filter(|(_, value)| value.as_str() == Some(STARS))
        .map(|(name, _)| name.clone())
        .collect()
}

/// Each header's `"***"` in `config`, worked out against `current`.
/// For an import (`missing` given), a header with no value to keep is
/// named there instead of being a problem.
fn headers(
    config: &mut Map<String, Value>,
    current: &Table,
    problems: &mut Problems,
    mut missing: Option<&mut Vec<String>>,
) {
    for (index, named, entry, before) in entries(config, "endpoint", current) {
        let moved =
            before.is_some_and(|before| address(before) != address_sent(entry.get("base_url")));
        let had = table_of(before, "headers");
        let Some(Value::Object(sent)) = entry.get_mut("headers") else {
            continue;
        };
        for name in starred(sent) {
            let value = had
                .and_then(|had| had.get(&name))
                .and_then(Toml::as_str)
                .filter(|text| !text.is_empty());
            match value {
                Some(text) if !moved => {
                    sent.insert(name, Value::String(text.to_owned()));
                }
                _ => {
                    sent.remove(&name);
                    let setting = format!("endpoint.{named}.headers.{name}");
                    if let Some(missing) = missing.as_deref_mut() {
                        missing.push(setting);
                    } else if !moved {
                        let place = Place::item("endpoint", index).then("headers").then(&name);
                        let message = format!("{setting}: there is no saved value to keep");
                        problems.add(Problem::at(place, message).hinted(NO_VALUE_HINT));
                    }
                }
            }
        }
    }
}

/// Each `env` value's `"***"` in `config`, worked out against `disk`.
fn env(config: &mut Map<String, Value>, disk: &Table) {
    for (_, _, entry, before) in entries(config, "local_model", disk) {
        let had = table_of(before, "env");
        let Some(Value::Object(sent)) = entry.get_mut("env") else {
            continue;
        };
        for name in starred(sent) {
            if let Some(text) = had.and_then(|had| had.get(&name)).and_then(Toml::as_str) {
                sent.insert(name, Value::String(text.to_owned()));
            }
        }
    }
}

#[cfg(test)]
#[path = "hidden_values-tests.rs"]
mod tests;
