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
//!    is 422 `config_changed_since_staging`: hand edits are the owner's
//!    own, and an apply never undoes one (the conductor's decision, 13.5
//!    review). The staged file is checked once more as a whole, against
//!    the disk as it is now ([`stage::recheck`]): every check a load makes,
//!    the 1 MiB limit (OVERNIGHT-DECISIONS.md 366) and no `"***"` written
//!    as a key (decision 377). With keys staged, the store must be readable
//!    and the key file not damaged (S-2.13).
//! 2. (The home-network listener is part 26f.)
//! 3. Just before writing, nothing is written when a revert cancelled the
//!    apply or the request stopped waiting. The files are written as
//!    [`write`](mod@write) says; an apply cut short by a stop is finished or undone at
//!    the next start ([`recover`]).
//!
//! The saved keys are then read again and hidden from the log (S-2.13,
//! S-3.15). While it runs, the progress summary is busy with `applying
//! settings` (C-7.4, S-10.23). Nothing takes effect before the next start
//! until part 26f, so an apply that changed something answers
//! `restart_required: true` and `reloaded: false`. Staging, reverting and
//! applying run one at a time ([`super::lock`]): an edit staged while an
//! apply runs waits, and becomes the next staged edit.

use std::time::Instant;

use crate::log::Secrets;
use crate::progress::{Progress, Summary};
use crate::settings::stage::{self, Place, files};
use crate::settings::view::config;

pub(crate) mod recover;
mod routes;
#[cfg(test)]
pub(crate) mod test_home;
pub(crate) mod write;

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
    /// 422 `config_write_rejected`, with the message.
    Rejected(String),
    /// 500 `config_read_error`: the settings file cannot be read; why.
    Unreadable(String),
    /// 500 `pending_config_error`: a staged file cannot be read; why.
    Pending(String),
    /// 500 `config_write_error`: why the files were not written.
    NotWritten(String),
    /// 422 `config_changed_since_staging`: the settings file was edited by
    /// hand since the edit was staged; with the message.
    Changed(String),
    /// 503 `apply_cancelled`: a revert came first.
    Cancelled,
    /// The request's time limit passed before anything was written.
    Late,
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
) -> Result<Applied, Refusal> {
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
    let Some(text) = files::read_next(path).map_err(Refusal::Pending)? else {
        return Ok(Applied {
            applied: false,
            reloaded: false,
            restart_required: false,
        });
    };
    let keys = files::staged_keys(path, place.store).map_err(Refusal::Pending)?;
    if let Err(why) = files::drop_stale(path, place.store) {
        tracing::warn!("{why}");
    }
    job.progress.set(Summary {
        busy: true,
        text: APPLYING.to_owned(),
    });
    let _busy = Busy(job.progress);
    let (disk_text, disk) = config::read_text(path).map_err(Refusal::Unreadable)?;
    // A hand edit since staging is the owner's own: an apply never undoes it
    // (the conductor's decision, 13.5 review).
    if !files::staged_from(path, &text, &disk_text).map_err(Refusal::Pending)? {
        return Err(Refusal::Changed(format!(
            "the settings file {} was edited by hand since this change was staged, and applying it would undo that edit: revert the staged change, then stage it again",
            path.display()
        )));
    }
    stage::recheck(place, &text, &disk).map_err(|refusal| match refusal {
        stage::Refusal::Rejected(message) => Refusal::Rejected(message),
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
    Ok(Applied {
        applied: true,
        reloaded: false,
        restart_required: text != disk_text || keys.is_some(),
    })
}

#[cfg(test)]
#[path = "apply-tests.rs"]
mod tests;
