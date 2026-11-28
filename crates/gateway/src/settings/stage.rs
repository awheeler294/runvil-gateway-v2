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
//! A refusal stages nothing. Keys are handled as [`secrets`] says, the
//! values of headers and of a model's `env` as [`hidden_values`] says, and
//! a `${NAME}` reference as a key only as [`references`] allows; the
//! staged file is the file on disk edited as [`document`] says; a key that
//! may not send keys sends none ([`keys_sent`], E-3.5). Who staged
//! what is kept with the staged edit ([`review::by`], E-1.15). A dry run
//! (`?dry_run=true`, E-1.4, [`dry_run`]) makes every check and writes
//! nothing.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use toml::Table;

use super::network::READ_CAP;
use super::problem::{Place as Spot, Problem, Problems, Refused};
use super::store::{Raw, Store};
use super::view::config;
use super::{Settings, SettingsError, dot_env, expand, parse_against, unsaved_key};
use crate::startup::places::Places;
use review::by::{self, By, Who};

mod checks;
mod document;
pub(crate) mod dry_run;
pub(crate) mod files;
mod hf_cache;
mod hidden_values;
mod import;
pub(crate) mod keys_sent;
mod references;
pub(crate) mod refusals;
pub(crate) mod review;
pub(crate) mod routes;
mod scan_disk;
mod sealed;
mod secrets;

use checks::overlaps;
pub(crate) use checks::star_keys;
pub(crate) use import::Imported;
use sealed::{Keys, keys_to_stage};

/// Where the document sent is in the body: problems point under it (E-1.5).
const DOCUMENT: &str = "/config";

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
    /// 403 `api_key_scope_refused`: new key text from a key that may not
    /// send keys (E-3.5), at these pointers into the body.
    KeysNotAllowed(Vec<String>),
    /// 403 `sign_in_required`: an edit that turns the public address on,
    /// from a caller without the sign-in cookie (S-3.21).
    SignInRequired,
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

/// A staging write checked, nothing written yet.
pub(crate) struct Ready {
    /// The staged settings file's text.
    text: String,
    /// The settings file's text it is made from.
    disk_text: String,
    /// The staged keys; `None` when they are the saved keys.
    keys: Option<Vec<Raw>>,
    /// The staged settings file.
    pub(crate) table: Table,
    /// Every key as it would be once applied.
    pub(crate) future: Vec<Raw>,
    /// Who staged what, this write included (E-1.15).
    pub(crate) who: Who,
    /// What an import left out or kept (E-1.21); empty for other writes.
    pub(crate) imported: Imported,
}

/// Stages the edit in `body` (S-2.7) as the Gateway's own key would.
#[cfg(test)]
pub(crate) fn stage(place: &Place<'_>, body: &[u8]) -> Result<Vec<PathBuf>, Refusal> {
    stage_as(place, body, &By::kind(by::Kind::GatewayKey))
}

/// Stages the edit in `body` (S-2.7) for `caller`: the staged files
/// written, or the refusal; nothing is staged when refused.
pub(crate) fn stage_as(
    place: &Place<'_>,
    body: &[u8],
    caller: &By,
) -> Result<Vec<PathBuf>, Refusal> {
    write(place, &ready(place, body, caller, (Keys::Sealed, false))?)
}

/// Stages the import in `body` (E-1.21) for `caller`: the staged files
/// written and what the import left out or kept, or the refusal; nothing
/// is staged when refused.
pub(crate) fn import_as(
    place: &Place<'_>,
    body: &[u8],
    caller: &By,
) -> Result<(Vec<PathBuf>, Imported), Refusal> {
    let ready = ready(place, body, caller, (Keys::Sealed, true))?;
    Ok((write(place, &ready)?, ready.imported))
}

/// Writes the staged files of `ready`, unless the request stopped waiting.
fn write(place: &Place<'_>, ready: &Ready) -> Result<Vec<PathBuf>, Refusal> {
    // A request that stopped waiting stages nothing (decision 13).
    if place
        .deadline
        .is_some_and(|deadline| std::time::Instant::now() >= deadline)
    {
        return Err(Refusal::Late);
    }
    files::write_by(
        place.settings_file,
        place.store,
        (&ready.text, &ready.disk_text),
        ready.keys.as_deref(),
        &ready.who,
    )
    .map_err(Refusal::NotWritten)
}

/// The edit in `body` checked as staging it for `caller` would check it
/// (a dry run, E-1.4), as an import (E-1.21) when `import`, with nothing
/// written: what would be staged, or the same refusal.
pub(crate) fn try_stage(
    place: &Place<'_>,
    body: &[u8],
    caller: &By,
    import: bool,
) -> Result<Ready, Refusal> {
    ready(place, body, caller, (Keys::StandIn, import))
}

/// Every check of staging the edit in `body` for `caller`, nothing
/// written; new keys held as `how` says, as an import when `import`.
fn ready(
    place: &Place<'_>,
    body: &[u8],
    caller: &By,
    (how, import): (Keys, bool),
) -> Result<Ready, Refusal> {
    let mut sent = document_of(body)?;
    let path = place.settings_file;
    // Each problem points into the document as sent (E-1.5).
    let listed = |message: String, problems: &Problems| Refused {
        message,
        errors: problems.listed(Some(DOCUMENT)),
    };
    let rejected = |problems: Problems| {
        let message = SettingsError::Invalid {
            path: path.to_path_buf(),
            problems: problems.clone(),
        };
        Refusal::Rejected(listed(message.to_string(), &problems))
    };
    if sent.contains_key("active_profile") {
        let mut problems = Problems::default();
        let at = Spot::key(&["active_profile"]);
        problems.add(Problem::at(at, ACTIVE_PROFILE).hinted(ACTIVE_PROFILE_HINT));
        return Err(rejected(problems));
    }
    // Keys never pass through a key that may not send them (E-3.5).
    if !caller.may_send_keys() {
        let found = keys_sent::sent_keys(&sent);
        if !found.is_empty() {
            return Err(Refusal::KeysNotAllowed(found));
        }
    }
    let (disk_text, disk) = config::read_text(path).map_err(Refusal::Unreadable)?;
    let mut imported = Imported::default();
    if import {
        imported.kept_from_disk = import::keep_from_disk(&mut sent, &disk);
    }
    let applied = place.store.raw();
    let staged_keys = files::staged_edit(path, place.store)
        .ok()
        .flatten()
        .and_then(|(_, keys)| keys);
    let staged_text = files::read_next(path).ok().flatten();
    let staged_file: Option<Table> = staged_text.as_deref().and_then(|text| text.parse().ok());
    let mut wanted = sent.clone();
    let mut plan = secrets::plan_as(
        &mut wanted,
        &secrets::Current {
            disk: &disk,
            applied: applied.as_deref().unwrap_or_default(),
            staged: staged_keys.as_deref(),
            staged_file: staged_file.as_ref(),
        },
        import,
    );
    let current = staged_file.as_ref().unwrap_or(&disk);
    let missing = import.then_some(&mut plan.missing);
    let kept = hidden_values::keep_as(&mut wanted, current, &disk, missing);
    plan.problems.extend(kept);
    imported.secrets_missing = std::mem::take(&mut plan.missing);
    // A setting kept from disk keeps the file's own reference (E-1.21).
    let checked_refs = import::without(&sent, &imported.kept_from_disk);
    plan.problems
        .extend(references::added(&checked_refs, current));
    let text = document::merged(&disk_text, &wanted).map_err(Refusal::Unreadable)?;
    let staged: Table = text.parse().unwrap_or_default();
    if let Some(refused) = hand_edited(&refusals::hand_edits(&sent, &disk, &staged)) {
        return Err(Refusal::Rejected(refused));
    }
    // Nobody while it is locked (decision 621), then only the owner, turns
    // the public address on (S-3.21).
    if refusals::turns_tunnel_on(current, &staged) {
        refusals::may_turn_tunnel_on(caller, place)?;
    }
    if let Some(refused) = refusals::set_by_environment(&sent, &disk, place) {
        return Err(refused);
    }
    if plan.new_hf_token && refusals::token_set_by(&disk, place.var) {
        return Err(refusals::one(
            Spot::key(&["hf", "token"]),
            "The Hugging Face token is set by the environment variable HF_TOKEN.".to_owned(),
        ));
    }
    let (mut problems, _) = checked(place, &text, (&disk, &staged), plan.problems);
    problems.extend(star_keys(&staged));
    if !problems.is_empty() {
        return Err(rejected(problems));
    }
    let keys = keys_to_stage(place.store, &plan.keys, &applied, how)?;
    let saved = applied.unwrap_or_default();
    let future = keys.clone().unwrap_or_else(|| saved.clone());
    let who = match (&staged_file, staged_text.as_deref()) {
        (Some(before), text) => {
            let before = (before, staged_keys.as_deref().unwrap_or(&saved));
            credited(path, (before, text), (&staged, &future), caller)
        }
        (None, _) => Who::new(caller),
    };
    Ok(Ready {
        text,
        disk_text,
        keys,
        table: staged,
        future,
        who,
        imported,
    })
}

/// The refusal of a write changing the settings only a hand edit changes,
/// `hand` (S-2.11), one problem for each, pointing into the document as
/// sent (E-1.5); `None` when there are none.
fn hand_edited(hand: &[(String, Spot)]) -> Option<Refused> {
    if hand.is_empty() {
        return None;
    }
    let mut problems = Problems::default();
    for (name, at) in hand {
        let problem = Problem::at(at.clone(), format!("{HAND_EDIT}: {name}"));
        problems.add(problem.hinted(HAND_EDIT_HINT));
    }
    let names: Vec<&str> = hand.iter().map(|(name, _)| name.as_str()).collect();
    Some(Refused {
        message: format!("{HAND_EDIT}: {}", names.join(", ")),
        errors: problems.listed(Some(DOCUMENT)),
    })
}

/// Who staged what after a write by `caller` that turns the staged edit
/// `before` (its table and keys, and its text, whose record says who
/// staged it so far) into `after` (its table and keys): the paths it
/// changes take the caller (E-1.15). A record written before this build
/// keeps no one: its changes stay credited to no one until a write
/// changes them.
fn credited(
    path: &Path,
    ((before, keys), text): ((&Table, &[Raw]), Option<&str>),
    (after, future): (&Table, &[Raw]),
    caller: &By,
) -> Who {
    let earlier = text
        .and_then(|text| files::who_for(path, text).ok().flatten())
        .unwrap_or_else(Who::unknown);
    let before = review::marked(before, keys);
    let after = review::marked(after, future);
    earlier.after(&by::changed(&before, &after), caller)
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
/// (the table `staged`), S-2.20's overlaps, S-19.16's steps on disk for
/// the scan folders it adds ([`scan_disk`]), and `more` (the keys'). A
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
    // S-19.16's steps on disk for the scan folders the edit adds.
    let mut resolved = staged.clone();
    expand::expand(&mut resolved, &var, &mut Problems::default());
    problems.extend(scan_disk::problems(place, &resolved, &on_disk));
    if let Some(found) = cache_problem {
        // S-2.17's own checks take the place of the start-up ones.
        problems.retain(|problem| !problem.message.starts_with("hf.cache_dir ("));
        if let Some(found) = found {
            problems.at(Spot::key(&["hf", "cache_dir"]), found);
        }
    }
    problems.extend(more);
    // Values quoted as written, never what a reference gave (S-2.12).
    let used = expand::used(&[staged, disk], &var);
    problems.rewrite(|message| expand::written_back(message, &used));
    problems.dedupe();
    (problems, settings)
}

#[cfg(test)]
#[path = "stage-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "stage/errors-tests.rs"]
mod errors_tests;

#[cfg(test)]
#[path = "stage/environment-tests.rs"]
mod environment_tests;
