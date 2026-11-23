//! The checks of a `[[local_model]]` entry's `extra_args`, `chat_template`
//! and `env` that depend on who wrote the value: the owner, by hand in
//! `gateway.toml`, or a program holding the key, through a staged edit
//! (S-2.11). Each staged entry is compared with the entry of the same name
//! in `gateway.toml` as it is on disk now; at start-up there is nothing to
//! compare with, so every value is the owner's.
//!
//! - `extra_args` (S-11.16): a list a staged edit adds or changes (a new
//!   entry's included) gets every check of S-11.15; any other list gets
//!   only step 6, the paths of file options
//!   ([`crate::llama::extra_args`]).
//! - `chat_template` (S-11.21): one a staged edit adds or changes is
//!   checked by S-11.20 ([`crate::llama::template_check`]); one written by
//!   hand never stops start-up.
//! - `env` (S-11.24): changed only by hand; [`env_changes`] names each
//!   entry whose `env` a staged edit adds, changes or removes (a new entry
//!   may have none; an empty table counts as none). A whole entry removed
//!   takes its `env` with it.
//!
//! Problems read `local_model "<name>": <message>` (S-2.4). Staging (part
//! 26d) hooks these in; until then only start-up calls [`check`].

use toml::{Table, Value};

use crate::llama::{extra_args, template_check};

/// The `[[local_model]]` entries of `document` that have a name, each with
/// it.
fn entries(document: &Table) -> impl Iterator<Item = (&str, &Table)> {
    document
        .get("local_model")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_table)
        .filter_map(|entry| Some((entry.get("name")?.as_str()?, entry)))
}

/// The first entry named `name` in `document`.
fn named<'a>(document: &'a Table, name: &str) -> Option<&'a Table> {
    entries(document)
        .find(|(found, _)| *found == name)
        .map(|(_, entry)| entry)
}

/// Whether the staged `entry`'s `key` differs from the entry of the same
/// name on disk (missing there counts as different).
fn changed(entry: &Table, on_disk: Option<&Table>, key: &str) -> bool {
    on_disk.and_then(|disk| disk.get(key)) != entry.get(key)
}

/// Adds S-2.4's problems of the `extra_args` and `chat_template` of the
/// entries of `document`, compared with `on_disk` (`None` at start-up).
pub(super) fn check(document: &Table, on_disk: Option<&Table>, problems: &mut Vec<String>) {
    for (name, entry) in entries(document) {
        let disk_entry = on_disk.map(|disk| named(disk, name));
        if let Some(list) = text_list(entry.get("extra_args")) {
            let checked = match disk_entry {
                Some(disk) if changed(entry, disk, "extra_args") => extra_args::check(&list),
                _ => extra_args::check_files(&list),
            };
            if let Err(problem) = checked {
                problems.push(format!("local_model \"{name}\": {problem}"));
            }
        }
        if let Some(disk) = disk_entry
            && changed(entry, disk, "chat_template")
            && let Some(template) = set_template(entry.get("chat_template"))
            && let Err(problem) = template_check::check(template)
        {
            problems.push(format!(
                "local_model \"{name}\": Chat template can't be used: {problem}"
            ));
        }
    }
}

/// `value` as a list of text, when it is one.
fn text_list(value: Option<&Value>) -> Option<Vec<String>> {
    value?
        .as_array()?
        .iter()
        .map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// A `chat_template` that is set and may be parsed: text that is not blank
/// and not over S-11.18's limit (that is refused by its size alone).
fn set_template(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty() && text.len() <= super::values::TEMPLATE_LIMIT)
}

/// An `env` as compared: left out or empty is none.
fn env_of(entry: Option<&Table>) -> Option<&Value> {
    entry
        .and_then(|entry| entry.get("env"))
        .filter(|env| env.as_table().is_none_or(|table| !table.is_empty()))
}

/// The settings `local_model.<name>.env` whose `env` the staged `document`
/// adds, changes or removes, compared with `on_disk` (S-11.24), in the
/// staged entries' order.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "staging (feature 26, part 26d) refuses them")
)]
pub(crate) fn env_changes(document: &Table, on_disk: &Table) -> Vec<String> {
    entries(document)
        .filter(|(name, entry)| env_of(Some(entry)) != env_of(named(on_disk, name)))
        .map(|(name, _)| format!("local_model.{name}.env"))
        .collect()
}

#[cfg(test)]
#[path = "model_edits-tests.rs"]
mod tests;
