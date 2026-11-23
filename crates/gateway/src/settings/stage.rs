//! Staging a settings edit (feature 26, part 26d): `PUT /admin/config`
//! (S-2.7) checks an edited configuration and keeps it as a staged edit,
//! `gateway.toml.next` and, when keys change, `gateway.secrets.toml.next`
//! ([`files`]); nothing takes effect until it is applied (S-2.9, part
//! 26e). The review (`GET /admin/config-pending`, `GET /admin/config-dirty`,
//! S-2.8, [`review`]) and the revert (`POST /admin/config-revert`, S-2.10)
//! read and delete those files. The routes are in `stage/routes.rs`; the
//! three run one at a time ([`super::lock`]).
//!
//! A staged edit is refused, in S-2.7's order, when the document holds
//! `active_profile` (S-2.5); when it changes a setting only a hand edit
//! changes (S-2.11, S-11.24, [`refusals`]); when it gives `[hf] cache_dir`
//! or a new `[hf] token` while an environment variable decides it (S-2.2,
//! S-2.17); and when the whole result fails a check a load would make
//! (S-2.4, S-2.5, S-2.17 to S-2.20), every problem in one answer, with
//! `${NAME}` resolved against the environment and `.env` as they are now.
//! A refusal stages nothing. Keys are handled as [`secrets`] says; the
//! staged file is the file on disk edited as [`document`] says.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use toml::Table;

use super::network::READ_CAP;
use super::problem::{Place as Spot, Problem, Problems, Refused};
use super::store::{Raw, Store};
use super::view::config;
use super::view::secrets::STARS;
use super::{Folders, Settings, SettingsError, dot_env, expand, parse_against, unsaved_key};
use crate::startup::places::Places;

mod document;
pub(crate) mod files;
mod hf_cache;
mod refusals;
pub(crate) mod review;
pub(crate) mod routes;
mod secrets;

/// How to fix a document holding `active_profile` (E-1.5).
const ACTIVE_PROFILE_HINT: &str = "Leave active_profile out of the document.";

/// S-2.7's refusal of a setting only a hand edit changes.
const HAND_EDIT: &str = "these settings can only be changed by editing gateway.toml";

/// How to fix a change to a setting only a hand edit changes (E-1.5).
const HAND_EDIT_HINT: &str =
    "Send it as GET /admin/config shows it; only a hand edit of gateway.toml may change it.";

/// How to fix a value an environment variable decides (E-1.5).
const SET_BY_ENVIRONMENT_HINT: &str = "Leave it as it is while the environment variable is set.";

/// S-2.5's problem with a document holding `active_profile`.
const ACTIVE_PROFILE: &str =
    "active_profile is not a setting: the profile is chosen with POST /admin/switch-profile";

/// What staging reads besides the document sent.
pub(crate) struct Place<'a> {
    /// The settings file; `.env` is beside it.
    pub(crate) settings_file: &'a Path,
    /// The saved keys.
    pub(crate) store: &'a Store,
    /// The places as the environment gives them (the Hugging Face cache's
    /// included), before any settings: for S-2.20's overlap check.
    pub(crate) places: &'a Places,
    /// The environment.
    pub(crate) var: &'a dyn Fn(&str) -> Option<String>,
    /// The environment, for paths.
    pub(crate) var_os: &'a dyn Fn(&str) -> Option<OsString>,
    /// When the request stops waiting: past it, nothing is staged.
    pub(crate) deadline: Option<std::time::Instant>,
}

/// Why an edit was not staged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// 400 `malformed_request`: the body is not a document.
    Malformed(String),
    /// 422 `config_write_rejected`, with the message and the list (E-1.5).
    Rejected(Refused),
    /// 422 `set_by_environment`, with the message and the list.
    SetByEnvironment(Refused),
    /// 500 `config_read_error`: the settings file cannot be read; why,
    /// for the log.
    Unreadable(String),
    /// 500 `config_write_error`: a staged file cannot be written; why.
    NotWritten(String),
    /// The request's time limit passed before anything was written.
    Late,
}

/// The `config` object of the request body `body` (S-2.7).
fn document_of(body: &[u8]) -> Result<Map<String, Value>, Refusal> {
    let value: Value = serde_json::from_slice(body)
        .map_err(|error| Refusal::Malformed(format!("the body is not JSON: {error}")))?;
    let Value::Object(mut body) = value else {
        return Err(Refusal::Malformed(
            "the body must be a JSON object with a `config` object".to_owned(),
        ));
    };
    match body.remove("config") {
        Some(Value::Object(config)) => Ok(config),
        _ => Err(Refusal::Malformed(
            "the body has no `config` object: send the whole configuration, as GET /admin/config gives it".to_owned(),
        )),
    }
}

/// Stages the edit in `body` (S-2.7): the staged files written, or the
/// refusal; nothing is staged when refused.
pub(crate) fn stage(place: &Place<'_>, body: &[u8]) -> Result<Vec<PathBuf>, Refusal> {
    let sent = document_of(body)?;
    let path = place.settings_file;
    // Each problem points into the document as sent (E-1.5).
    let listed = |message: String, problems: &Problems| Refused {
        message,
        errors: problems.listed(Some("/config")),
    };
    let rejected = |problems: Problems| {
        let message = SettingsError::Invalid {
            path: path.to_path_buf(),
            problems: problems.clone(),
        };
        Refusal::Rejected(listed(message.to_string(), &problems))
    };
    let one = |at: Spot, message: String| {
        let mut problems = Problems::default();
        problems.add(Problem::at(at, message.clone()).hinted(SET_BY_ENVIRONMENT_HINT));
        Refusal::SetByEnvironment(listed(message, &problems))
    };
    if sent.contains_key("active_profile") {
        let mut problems = Problems::default();
        let at = Spot::key(&["active_profile"]);
        problems.add(Problem::at(at, ACTIVE_PROFILE).hinted(ACTIVE_PROFILE_HINT));
        return Err(rejected(problems));
    }
    let (disk_text, disk) = config::read_text(path).map_err(Refusal::Unreadable)?;
    let applied = place.store.raw();
    let staged_keys = files::staged_edit(path, place.store)
        .ok()
        .flatten()
        .and_then(|(_, keys)| keys);
    let staged_file: Option<Table> = files::read_next(path)
        .ok()
        .flatten()
        .and_then(|text| text.parse().ok());
    let mut wanted = sent.clone();
    let plan = secrets::plan(
        &mut wanted,
        &secrets::Current {
            disk: &disk,
            applied: applied.as_deref().unwrap_or_default(),
            staged: staged_keys.as_deref(),
            staged_file: staged_file.as_ref(),
        },
    );
    let text = document::merged(&disk_text, &wanted).map_err(Refusal::Unreadable)?;
    let staged: Table = text.parse().unwrap_or_default();
    let hand = refusals::hand_edits(&sent, &disk, &staged);
    if !hand.is_empty() {
        // One problem for each setting (E-1.5).
        let mut problems = Problems::default();
        for (name, at) in &hand {
            let problem = Problem::at(at.clone(), format!("{HAND_EDIT}: {name}"));
            problems.add(problem.hinted(HAND_EDIT_HINT));
        }
        let names: Vec<&str> = hand.iter().map(|(name, _)| name.as_str()).collect();
        let message = format!("{HAND_EDIT}: {}", names.join(", "));
        return Err(Refusal::Rejected(listed(message, &problems)));
    }
    if let Some(name) = refusals::cache_set_by(&sent, &disk, place.var) {
        return Err(one(
            Spot::key(&["hf", "cache_dir"]),
            format!("The Hugging Face cache location is set by the environment variable {name}."),
        ));
    }
    if plan.new_hf_token && refusals::token_set_by(&disk, place.var) {
        return Err(one(
            Spot::key(&["hf", "token"]),
            "The Hugging Face token is set by the environment variable HF_TOKEN.".to_owned(),
        ));
    }
    let (mut problems, _) = checked(place, &text, (&disk, &staged), plan.problems);
    problems.extend(star_keys(&staged));
    if !problems.is_empty() {
        return Err(rejected(problems));
    }
    let keys = keys_to_stage(place.store, &plan.keys, &applied)?;
    // A request that stopped waiting stages nothing (decision 13).
    if place
        .deadline
        .is_some_and(|deadline| std::time::Instant::now() >= deadline)
    {
        return Err(Refusal::Late);
    }
    files::write(path, place.store, (&text, &disk_text), keys.as_deref())
        .map_err(Refusal::NotWritten)
}

/// S-2.9 step 1: the staged file `text` checked once more as a whole
/// against the file on disk now, `disk`: every check a load makes, as
/// staging makes them, and no `"***"` written as a key (S-2.7). (A file
/// edited by hand since staging is refused before this, so the settings
/// only a hand edit changes are as staging checked them.) The refusal,
/// `Rejected` with S-2.7's message, or the settings the staged file gives
/// (without saved keys, and with a stand-in key when it has none). The
/// apply sends no body, so the list's pointers are all `""` (E-1.5).
pub(crate) fn recheck(place: &Place<'_>, text: &str, disk: &Table) -> Result<Settings, Refusal> {
    let staged: Table = text.parse().unwrap_or_default();
    let (mut problems, settings) = checked(place, text, (disk, &staged), Problems::default());
    problems.extend(star_keys(&staged));
    if let (true, Some(settings)) = (problems.is_empty(), settings) {
        return Ok(settings);
    }
    let errors = problems.listed(None);
    let message = SettingsError::Invalid {
        path: place.settings_file.to_path_buf(),
        problems,
    };
    Err(Refusal::Rejected(Refused {
        message: message.to_string(),
        errors,
    }))
}

/// The text written at `[hf] cache_dir` in `table`.
fn cache_text(table: &Table) -> Option<&toml::Value> {
    table.get("hf")?.as_table()?.get("cache_dir")
}

/// Every problem of the staged file `text` (S-2.4), checked as a load
/// would check it, with the file on disk `disk` to compare models with
/// (S-11.16, S-11.21), S-2.17's checks when the edit changes the cache
/// (the table `staged`), S-2.20's overlaps, and `more` (the keys'). A
/// problem found twice is said once. Also the settings it gives, when it
/// could be read as settings.
fn checked(
    place: &Place<'_>,
    text: &str,
    (disk, staged): (&Table, &Table),
    more: Problems,
) -> (Problems, Option<Settings>) {
    let mut problems = Problems::default();
    if text.len() > READ_CAP {
        problems.push(
            "the settings file would be larger than 1 MiB, which the Gateway cannot read"
                .to_owned(),
        );
    }
    let dot_env = dot_env::read(&dot_env::beside(place.settings_file));
    let values = dot_env.values;
    let var = |name: &str| {
        (place.var)(name).or_else(|| {
            values
                .iter()
                .find(|(found, _)| found == name)
                .map(|(_, value)| value.clone())
        })
    };
    let mut on_disk = disk.clone();
    expand::expand(&mut on_disk, &var, &mut Problems::default());
    let cache = cache_text(staged).filter(|value| cache_text(disk) != Some(*value));
    let cache_problem = cache.map(|value| {
        value
            .as_str()
            .and_then(|text| hf_cache::problem(text, &place.places.home, place.var_os))
    });
    let parsed = parse_against(
        place.settings_file,
        text,
        &var,
        dot_env.problems,
        &mut unsaved_key,
        Some(&on_disk),
    );
    let settings = match parsed {
        Ok(settings) => Some(settings),
        Err(SettingsError::Invalid {
            problems: found, ..
        }) => {
            problems.extend(found);
            None
        }
        Err(other) => {
            problems.push(other.to_string());
            None
        }
    };
    // S-2.20, judged from the staged folders whatever else is wrong; after
    // a failed check of S-2.17 on the cache, its first problem is said.
    if !matches!(cache_problem, Some(Some(_))) {
        problems.extend(overlaps(place, staged, &var));
    }
    if let Some(found) = cache_problem {
        // S-2.17's own checks take the place of the start-up ones.
        problems.retain(|problem| !problem.message.starts_with("hf.cache_dir ("));
        if let Some(found) = found {
            problems.at(Spot::key(&["hf", "cache_dir"]), found);
        }
    }
    problems.extend(more);
    problems.dedupe();
    (problems, settings)
}

/// The staged store for `keys`, new keys encrypted (S-2.13); `None` when
/// it is the store as applied (`applied`), so no staged store is written.
/// A store that cannot be read is kept as it is: keys cannot be staged
/// over it.
fn keys_to_stage(
    store: &Store,
    keys: &[secrets::Key],
    applied: &Result<Vec<Raw>, String>,
) -> Result<Option<Vec<Raw>>, Refusal> {
    let unchanged = match applied {
        Ok(applied) => {
            keys.len() == applied.len()
                && keys
                    .iter()
                    .zip(applied)
                    .all(|(key, had)| matches!(key, secrets::Key::Kept(raw) if raw == had))
        }
        Err(_) => keys.is_empty(),
    };
    if unchanged {
        return Ok(None);
    }
    if let Err(why) = applied {
        return Err(Refusal::NotWritten(format!(
            "{why}; it is kept as it is, so keys cannot be staged until it can be read"
        )));
    }
    keys.iter()
        .map(|key| match key {
            secrets::Key::Kept(raw) => Ok(raw.clone()),
            secrets::Key::New(setting, typed) => store.seal(setting, &typed.0),
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
        .map_err(Refusal::NotWritten)
}

#[cfg(test)]
#[path = "stage-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "stage/errors-tests.rs"]
mod errors_tests;

/// S-2.20's problems of the folders the staged file `staged` places, its
/// references resolved through `var`, each at the folder setting involved.
fn overlaps(
    place: &Place<'_>,
    staged: &Table,
    var: &dyn Fn(&str) -> Option<String>,
) -> Vec<Problem> {
    let mut resolved = staged.clone();
    expand::expand(&mut resolved, var, &mut Problems::default());
    let section = |name: &str| resolved.get(name).and_then(toml::Value::as_table);
    let text = |name: &str, key: &str| {
        section(name)
            .and_then(|table| table.get(key))
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
    };
    let scan_dirs = section("local").and_then(|local| local.get("scan_dirs"));
    let folders = Folders::checked(
        text("local", "cache_dir"),
        text("local", "model_storage_dir"),
        text("hf", "cache_dir"),
        scan_dirs,
        &mut Problems::default(),
    );
    let folder = place
        .settings_file
        .parent()
        .unwrap_or_else(|| Path::new(""));
    let placed = folders.placed(&place.places.home, folder);
    place
        .places
        .clone()
        .with_folders(&placed)
        .overlapping(place.var_os)
        .into_iter()
        .map(|(key, problem)| {
            // The folder setting involved that the document gives: the
            // `[local]` one, else the cache (E-1.5).
            let written = |name: &str, key: &str| {
                staged
                    .get(name)
                    .and_then(toml::Value::as_table)
                    .is_some_and(|table| table.contains_key(key))
            };
            let at = if written("local", key) {
                Spot::key(&["local", key])
            } else if written("hf", "cache_dir") {
                Spot::key(&["hf", "cache_dir"])
            } else {
                Spot::whole()
            };
            Problem::at(at, problem)
        })
        .collect()
}

/// A problem for each key in the staged file `staged` written as `"***"`,
/// which stands for a key and is never one (S-2.7): it would otherwise be
/// sent to a provider as the key.
pub(crate) fn star_keys(staged: &Table) -> Problems {
    let mut found = Problems::default();
    stars_in(staged, ("", &Spot::whole()), &mut found);
    found
}

/// [`star_keys`] for `table`, at `path` (named so in messages) and
/// `spot`.
fn stars_in(table: &Table, (path, spot): (&str, &Spot), found: &mut Problems) {
    for (key, value) in table {
        let here = if path.is_empty() {
            key.clone()
        } else {
            format!("{path}.{key}")
        };
        let at = spot.clone().then(key);
        match value {
            toml::Value::String(text)
                if text == STARS && matches!(key.as_str(), "api_key" | "token") =>
            {
                found.at(at, format!(
                    "{here}: \"***\" stands for a key and is never written as one; send the key itself, or \"***\" only where a key is kept"
                ));
            }
            toml::Value::Table(inner) => stars_in(inner, (&here, &at), found),
            toml::Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    if let Some(inner) = item.as_table() {
                        let named = config::label(
                            inner.get("id").and_then(toml::Value::as_str),
                            inner.get("name").and_then(toml::Value::as_str),
                            index,
                        );
                        let entry = format!("{here}.{named}");
                        stars_in(inner, (&entry, &at.clone().at(index)), found);
                    }
                }
            }
            _ => {}
        }
    }
}
