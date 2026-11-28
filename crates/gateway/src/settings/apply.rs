//! Applying a staged edit (feature 26, part 26e): `POST /admin/config-apply`
//! (S-2.9, `apply/routes.rs`) writes the staged edit into `gateway.toml`
//! and the saved keys into `gateway.secrets.toml`. In order:
//!
//! 0. A `gateway.secrets.toml.previous` left by an earlier apply is dealt
//!    with first, as the next start would ([`recover`]); while it is still
//!    there, nothing is written (it may be the only copy of the old keys).
//! 1. The staged files are read (one that cannot be read is 500
//!    `pending_config_error`, and kept). A settings file edited by hand
//!    since the edit was staged (its digest, recorded at staging, differs)
//!    is 409 `config_file_changed` (E-1.3, decision 390): hand edits are
//!    the owner's own, and an apply never undoes one. The staged file is
//!    checked once more as a whole, against the disk as it is now
//!    ([`stage::recheck`]): every check a load makes, the 1 MiB limit
//!    (OVERNIGHT-DECISIONS.md 366) and no `"***"` written as a key
//!    (decision 377). With keys staged, the store must be readable and the
//!    key file not damaged (S-2.13).
//! 2. Changes that can fail are tried first, through [`Running::first`]:
//!    turning the public address on needs the sign-in cookie, then it
//!    starts (S-3.21); a failure writes nothing. (The home-network
//!    listener is part 26f.)
//! 3. Just before writing, nothing is written when a revert cancelled the
//!    apply or the request stopped waiting. The files are written as
//!    [`write`](mod@write) says; an apply cut short by a stop is finished or undone at
//!    the next start ([`recover`]).
//!
//! The saved keys are then read again and hidden from the log (S-2.13,
//! S-3.15). While it runs, the progress summary is busy with `applying
//! settings` (C-7.4, S-10.23). Step 4, the changes taking effect, is
//! [`effects`] (part 26f): `reloaded` and `restart_required` follow the
//! same rows the review shows (S-2.8). Staging, reverting and
//! applying run one at a time ([`super::lock`]): an edit staged while an
//! apply runs waits, and becomes the next staged edit.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use crate::log::Secrets;
use crate::progress::{Progress, Summary};
use crate::settings::Settings;
use crate::settings::stage::review::{self, Review};
use crate::settings::stage::{self, Place, files};
use crate::settings::view::config;
use crate::settings::view::entries::Entry;

pub(crate) mod effects;
pub(crate) mod recover;
mod routes;
#[cfg(test)]
pub(crate) mod test_home;
pub(crate) mod write;

/// E-1.3's message when `gateway.toml` was edited by hand since staging.
pub(crate) const FILE_CHANGED: &str = "gateway.toml was changed by hand after these changes were staged: stage them again or revert them.";

/// The progress text while an apply runs (C-7.4).
pub(crate) const APPLYING: &str = "applying settings";

/// What an apply needs besides the staged files.
pub(crate) struct Job<'a> {
    /// The settings file, the store, the places and the environment, as
    /// staging reads them; past `deadline`, nothing is written.
    pub(crate) place: Place<'a>,
    /// The progress summary.
    pub(crate) progress: &'a Progress,
    /// The log's hidden values.
    pub(crate) secrets: &'a Secrets,
    /// Whether a revert cancelled the apply.
    pub(crate) cancelled: &'a dyn Fn() -> bool,
    /// What runs now, to tell which changes take effect at once (step 4);
    /// `None` only in tests of the files.
    pub(crate) running: Option<Running<'a>>,
}

/// What runs now (S-2.9 step 4).
pub(crate) struct Running<'a> {
    /// The settings in effect.
    pub(crate) settings: &'a Settings,
    /// Each setting's entry, with its value in effect (S-2.6).
    pub(crate) entries: &'a BTreeMap<String, Entry>,
    /// `gateway.state.toml`, the saved profile selection.
    pub(crate) state_file: &'a Path,
    /// The profile running.
    pub(crate) profile: Option<&'a str>,
    /// Step 2: tries what can fail, given the settings the staged file
    /// gives, before anything is written.
    pub(crate) first: &'a dyn Fn(&Settings) -> Result<(), Refusal>,
}

/// An apply's outcome and, when an edit was applied, the settings the
/// file now gives, with the saved keys read again: step 4 takes them into
/// effect ([`effects`]).
#[derive(Debug)]
pub(crate) struct Outcome {
    /// The answer.
    pub(crate) applied: Applied,
    /// The settings applied.
    pub(crate) settings: Option<Settings>,
    /// The rows applied, as the review showed them (for the change log,
    /// E-1.19); empty when nothing was applied or what runs is not known.
    pub(crate) changes: Vec<review::rows::Change>,
}

/// `POST /admin/config-apply`'s outcome (S-2.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_field_names,
    reason = "the spec names the field `applied` (S-2.9)"
)]
pub(crate) struct Applied {
    /// Whether an edit was staged and is now applied.
    pub(crate) applied: bool,
    /// Whether any change took effect at once.
    pub(crate) reloaded: bool,
    /// Whether a change waits for the next start.
    pub(crate) restart_required: bool,
}

/// Why an edit was not applied. In each case nothing is written and the
/// staged edit stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// 422 `config_write_rejected`, with the message and the list
    /// (E-1.5).
    Rejected(crate::settings::problem::Refused),
    /// 500 `config_read_error`: the settings file cannot be read; why.
    Unreadable(String),
    /// 500 `pending_config_error`: a staged file cannot be read; why.
    Pending(String),
    /// 500 `config_write_error`: why the files were not written.
    NotWritten(String),
    /// 409 `config_file_changed`: the settings file was edited by hand
    /// since the edit was staged (E-1.3); with the message.
    Changed(String),
    /// 503 `apply_cancelled`: a revert came first.
    Cancelled,
    /// The request's time limit passed before anything was written.
    Late,
    /// 403 `sign_in_required`: the edit turns the public address on and
    /// the caller has no sign-in cookie (S-3.21).
    SignInRequired,
    /// 500 `apply_reload_failed`: a change could not take effect (step
    /// 2); why.
    ReloadFailed(String),
}

/// Clears the progress summary when the apply ends, unless another task's
/// text took its place.
struct Busy<'a>(&'a Progress);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.clear_if(|summary| summary.text == APPLYING);
    }
}

/// Applies the staged edit as the module says, asking `hook` before each
/// write ([`write::go`] outside tests).
pub(crate) fn apply(
    job: &Job<'_>,
    hook: &dyn Fn(write::Point) -> write::Flow,
) -> Result<Outcome, Refusal> {
    let place = &job.place;
    let path = place.settings_file;
    // A `.previous` left by an earlier apply may be the only copy of the
    // keys before it: it is dealt with as the next start would, and while
    // it is still there nothing is written.
    let previous = place.store.previous_file();
    if previous.exists() {
        recover::at_start(path, place.store);
        if previous.exists() {
            return Err(Refusal::NotWritten(format!(
                "{} is left from an earlier apply and could not be dealt with; the Gateway's log says why",
                previous.display()
            )));
        }
    }
    // A staged file or staged keys that cannot be read are kept as they
    // are, never taken for stale.
    // A staged edit whose keys file is not the one its record names is
    // incomplete: nothing is written or deleted.
    let Some((text, keys)) = files::staged_edit(path, place.store).map_err(Refusal::Pending)?
    else {
        return Ok(Outcome {
            applied: Applied {
                applied: false,
                reloaded: false,
                restart_required: false,
            },
            settings: None,
            changes: Vec::new(),
        });
    };
    job.progress.set(Summary {
        busy: true,
        text: APPLYING.to_owned(),
    });
    let _busy = Busy(job.progress);
    let (disk_text, disk) = config::read_text(path).map_err(Refusal::Unreadable)?;
    // A hand edit since staging is the owner's own: an apply never undoes it
    // (the conductor's decision, 13.5 review).
    if !files::staged_from(path, &text, &disk_text).map_err(Refusal::Pending)? {
        return Err(Refusal::Changed(FILE_CHANGED.to_owned()));
    }
    let mut settings = stage::recheck(place, &text, &disk).map_err(|refusal| match refusal {
        stage::Refusal::Rejected(refused) => Refusal::Rejected(refused),
        other => Refusal::NotWritten(format!("{other:?}")),
    })?;
    if keys.is_some() {
        if let Err(why) = place.store.raw() {
            return Err(Refusal::NotWritten(format!(
                "{why}; it is kept as it is, so the staged keys cannot be saved until it can be read"
            )));
        }
        if let Some(why) = place.store.key_problem() {
            return Err(Refusal::NotWritten(why));
        }
    }
    // The rows the review shows, worked out before the staged files go.
    let changes = rows(job)?;
    if let Some(running) = &job.running {
        (running.first)(&settings)?;
    }
    if (job.cancelled)() {
        return Err(Refusal::Cancelled);
    }
    if place
        .deadline
        .is_some_and(|deadline| Instant::now() >= deadline)
    {
        return Err(Refusal::Late);
    }
    let staged = write::Staged {
        settings_file: path,
        store: place.store,
        text: &text,
        keys: keys.as_deref(),
    };
    write::write(&staged, hook).map_err(|failed| match failed {
        write::Failed::NotWritten(why) => Refusal::NotWritten(why),
        write::Failed::Stopped => Refusal::NotWritten("the apply was stopped".to_owned()),
    })?;
    // The saved keys are read again (S-2.13) and hidden from the log.
    let saved = place.store.read();
    saved.hide(job.secrets);
    for warning in saved.warnings() {
        tracing::warn!("{warning}");
    }
    // Each connection, and the web search, with no key in the file uses
    // its saved one (S-2.2).
    settings.fill_saved(saved);
    let (reloaded, restart_required) = match &changes {
        Some(changes) => effects::answer(changes),
        None => (false, text != disk_text || keys.is_some()),
    };
    Ok(Outcome {
        applied: Applied {
            applied: true,
            reloaded,
            restart_required,
        },
        settings: Some(settings),
        changes: changes.unwrap_or_default(),
    })
}

/// The rows of the staged edit against what runs (S-2.8), for step 4's
/// answer; `None` when what runs is not known (tests of the files).
fn rows(job: &Job<'_>) -> Result<Option<Vec<review::rows::Change>>, Refusal> {
    let Some(running) = &job.running else {
        return Ok(None);
    };
    review::pending(&Review {
        settings_file: job.place.settings_file,
        store: job.place.store,
        state_file: running.state_file,
        running: running.settings.written.table(),
        settings: running.entries,
        running_profile: running.profile,
    })
    .map(|pending| Some(pending.changes))
    .map_err(Refusal::Pending)
}

#[cfg(test)]
#[path = "apply-tests.rs"]
mod tests;
