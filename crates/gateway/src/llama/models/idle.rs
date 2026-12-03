//! What idle unload (S-10.14) and the saving of conversations before it
//! (S-10.18) read of the models' states, each in one step under the
//! states' lock.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use super::usage::unload_entry;
use super::{Entry, Models, State, Unload};

/// What saving a ready model's conversations needs of it (S-10.18).
#[derive(Debug, Clone)]
pub(crate) struct SaveFacts {
    /// Its model server's port on `127.0.0.1`.
    pub(crate) port: u16,
    /// Its model server's key.
    pub(crate) key: String,
    /// The context its model server reports.
    pub(crate) context: Option<u32>,
    /// Its command line after the fixed start, the port left out.
    pub(crate) args: Vec<OsString>,
    /// The model file it was started from.
    pub(crate) file: PathBuf,
    /// The model server program.
    pub(crate) program: PathBuf,
}

/// Whether `entry` is due for idle unload: `ready`, no request in
/// progress, unused for at least `idle`, and not spared by
/// `requested_only` (S-10.14, S-10.16).
fn due(entry: &Entry, idle: Duration, requested_only: bool) -> bool {
    !idle.is_zero()
        && entry.state == State::Ready
        && entry.in_progress == 0
        && entry.last_used.elapsed() >= idle
        && (!requested_only || entry.requested)
}

impl Models {
    /// Whether a request began `name`'s latest load (S-10.16), for tests.
    #[cfg(test)]
    pub(crate) fn was_requested(&self, name: &str) -> bool {
        self.read(|entries| entries.iter().any(|e| e.name == name && e.requested))
    }

    /// The models due for idle unload, in the states' order; none while
    /// `idle` is 0 (idle unload does not apply).
    pub(crate) fn idle_models(&self, idle: Duration, requested_only: bool) -> Vec<String> {
        self.read(|entries| {
            entries
                .iter()
                .filter(|entry| due(entry, idle, requested_only))
                .map(|entry| entry.name.clone())
                .collect()
        })
    }

    /// Whether `name` is due for idle unload now (see [`Models::idle_models`]).
    pub(crate) fn is_due(&self, name: &str, idle: Duration, requested_only: bool) -> bool {
        self.read(|entries| {
            entries
                .iter()
                .any(|entry| entry.name == name && due(entry, idle, requested_only))
        })
    }

    /// An ordinary unload of `name` (S-10.8, without `force`) made only
    /// while it is still due, in one step: what the unload found and the
    /// seconds it was idle, or `None` when it is not due (S-10.18's checks
    /// after saving).
    pub(crate) fn unload_if_due(
        &self,
        name: &str,
        idle: Duration,
        requested_only: bool,
    ) -> Option<(Unload, u64)> {
        let unloaded = {
            let mut entries = self
                .0
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let entry = entries.iter_mut().find(|entry| entry.name == name)?;
            if !due(entry, idle, requested_only) {
                return None;
            }
            let seconds = entry.last_used.elapsed().as_secs();
            (unload_entry(entry, false, false), seconds)
        };
        self.woken();
        Some(unloaded)
    }

    /// Whether `name` is `ready`, answering no request and unused since
    /// `since`.
    pub(crate) fn quiet_since(&self, name: &str, since: Instant) -> bool {
        self.read(|entries| {
            entries.iter().any(|entry| {
                entry.name == name
                    && entry.state == State::Ready
                    && entry.in_progress == 0
                    && entry.last_used <= since
            })
        })
    }

    /// What saving `name`'s conversations needs, when it is `ready` and
    /// was started by a load.
    pub(crate) fn save_facts(&self, name: &str) -> Option<SaveFacts> {
        self.read(|entries| {
            let entry = entries
                .iter()
                .find(|entry| entry.name == name && entry.state == State::Ready)?;
            let upstream = entry.upstream.as_ref()?;
            let (file, program, options) = entry.launched.as_ref()?.run();
            Some(SaveFacts {
                port: upstream.port,
                key: upstream.key.clone(),
                context: entry.listing.as_ref().and_then(|listing| listing.context),
                args: options.args.clone(),
                file: file.to_path_buf(),
                program: program.to_path_buf(),
            })
        })
    }

    /// `name` unused for `by` longer, for tests of idle unload.
    #[cfg(test)]
    pub(crate) fn age(&self, name: &str, by: Duration) {
        self.change(name, |entry| {
            entry.last_used = Instant::now().checked_sub(by).unwrap_or(entry.last_used);
        });
    }
}

#[cfg(test)]
#[path = "idle-tests.rs"]
mod tests;
