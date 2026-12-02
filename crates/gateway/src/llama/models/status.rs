//! What `GET /admin/status` reads of each local model (S-10.24, S-10.25):
//! its state and error, its model server's process id, the requests in
//! progress and the time since it was last used (S-10.10), the restarts
//! (S-1.17), the load's bytes (S-10.22), its request slots (S-8.16) and
//! the context it runs with. The route's own shape is
//! [`crate::progress`]'s.

use std::sync::PoisonError;

use super::{Entry, Models, State};

/// One model's entry as the Gateway holds it, before names and paths are
/// hidden from the caller (S-3.9, S-3.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    /// Its state (S-10.1).
    pub(crate) state: State,
    /// Its last failure.
    pub(crate) error: Option<String>,
    /// Its model server runs and it is `ready`.
    pub(crate) loaded: bool,
    /// Its model server's process id, once started.
    pub(crate) pid: Option<u32>,
    /// Requests in progress on it (S-10.10).
    pub(crate) in_progress: usize,
    /// Whole seconds since it was last used (S-10.10).
    pub(crate) idle_seconds: u64,
    /// How many times its model server was started again after dying.
    pub(crate) restarts: u32,
    /// `bytes_loaded` (S-10.22).
    pub(crate) bytes_loaded: u64,
    /// `bytes_total` (S-10.22).
    pub(crate) bytes_total: u64,
    /// Its request slots: its `parallel` when it was loaded with one, else
    /// 1; `None` until its first load (S-8.16).
    pub(crate) slots: Option<u32>,
    /// The slots in use: the requests in progress, at most the slots,
    /// until the waiting lines exist (S-8.11 to S-8.13).
    pub(crate) running: Option<usize>,
    /// The requests waiting in its line: none until the lines exist.
    pub(crate) waiting: Option<usize>,
    /// The context its model server runs with, while ready.
    pub(crate) context: Option<u32>,
    /// The load report's warning (S-12.37).
    pub(crate) memory_warning: Option<String>,
    /// Why it runs on the processor (S-13.40).
    pub(crate) cpu_fallback: Option<&'static str>,
}

/// `entry`'s row; its `context`, `memory_warning` and `cpu_fallback` are
/// filled in by [`Models::status_row`].
fn row_of(entry: &Entry) -> Row {
    let (bytes_loaded, bytes_total) = match entry.state {
        State::Downloading => entry.download.unwrap_or((0, 0)),
        _ => entry.bytes,
    };
    let slots = entry.launched.as_ref().map(super::Launched::slots);
    Row {
        state: entry.state,
        error: entry.error.clone(),
        loaded: entry.state == State::Ready && entry.upstream.is_some(),
        pid: entry.server.as_ref().map(|server| server.pid()),
        in_progress: entry.in_progress,
        idle_seconds: entry.last_used.elapsed().as_secs(),
        restarts: entry.restarts,
        bytes_loaded,
        bytes_total,
        slots,
        running: slots.map(|slots| {
            entry
                .in_progress
                .min(usize::try_from(slots).unwrap_or(usize::MAX))
        }),
        waiting: slots.map(|_| 0),
        context: None,
        memory_warning: None,
        cpu_fallback: None,
    }
}

impl Models {
    /// `name`'s row; a name the states do not know reads as a model never
    /// loaded.
    pub(crate) fn status_row(&self, name: &str) -> Row {
        let row = self.read(|entries| {
            let entry = entries.iter().find(|entry| entry.name == name)?;
            Some(row_of(entry))
        });
        let mut row = row.unwrap_or_else(|| row_of(&Entry::new(name.to_owned())));
        row.context = self.context(name);
        row.memory_warning = self.memory_warning(name);
        row.cpu_fallback = self
            .cpu_fallback(name)
            .map(crate::llama::fallback::Reason::name);
        row
    }

    /// The known models not `unloaded` and not among `entries`, in the
    /// states' order: the models `local_models` lists after the
    /// `[[local_model]]` entries (S-10.24).
    pub(crate) fn not_unloaded_beside(&self, entries: &[String]) -> Vec<String> {
        self.read(|all| {
            all.iter()
                .filter(|entry| {
                    !entry.removed
                        && entry.state != State::Unloaded
                        && !entries.contains(&entry.name)
                })
                .map(|entry| entry.name.clone())
                .collect()
        })
    }

    /// How many model servers are running now (`local_children`,
    /// S-10.24): started and not exited.
    pub(crate) fn live_servers(&self) -> usize {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .filter_map(|entry| entry.server.as_ref())
            .filter(|server| server.exited().is_none())
            .count()
    }

    /// The Gateway's start time in Unix seconds.
    pub(crate) fn started_at(&self) -> u64 {
        self.0.created
    }
}

#[cfg(test)]
#[path = "status-tests.rs"]
mod tests;
