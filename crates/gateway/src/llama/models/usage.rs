//! What loads, unloads and requests need of the models' states: a load
//! begun, cancelled by an unload (S-10.9) or measured (S-10.22), the
//! requests in progress and the last-used time (S-10.10), and the models
//! that occupy room or may give way to another (S-10.11).

use std::sync::{Arc, PoisonError};
use std::time::Instant;

use tokio::sync::watch;

use super::{Entry, Models, State};
use crate::llama::fallback::Reason;
use crate::llama::server::Server;

/// What an unload finds (S-10.8, S-10.9).
#[derive(Debug, Default)]
pub(crate) enum Unload {
    /// No model server ran: the model is `unloaded` now.
    #[default]
    Nothing,
    /// Its ready model server, taken from it: it is `unloaded` now, and the
    /// server is to be stopped.
    Stop(Arc<Server>),
    /// Its load is asked to stop, and its half-started model server, if
    /// any, is to be stopped; then the load is waited for.
    Cancel(Option<Arc<Server>>),
    /// It is answering this many requests.
    Busy(usize),
}

/// A model's load progress (S-10.22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoadProgress {
    /// Its state.
    pub(crate) state: State,
    /// Its last failure.
    pub(crate) error: Option<String>,
    /// `bytes_loaded`: while it downloads, the download's.
    pub(crate) loaded: u64,
    /// `bytes_total`: while it downloads, the download's.
    pub(crate) total: u64,
}

/// A load fetching its model's files right now (S-18.16).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fetching {
    /// The model's name.
    pub(crate) name: String,
    /// The bytes on the computer so far.
    pub(crate) done: u64,
    /// All the bytes, 0 until the file list is read.
    pub(crate) total: u64,
    /// When it began fetching (its first progress), else now.
    pub(crate) since: Instant,
}

/// A request in progress on a model (S-10.10), counted until it is
/// dropped, when its reply's last byte has been sent or dropped.
#[derive(Debug)]
pub(crate) struct InProgress {
    models: Models,
    name: String,
}

impl Drop for InProgress {
    fn drop(&mut self) {
        self.models.change(&self.name, |entry| {
            entry.in_progress = entry.in_progress.saturating_sub(1);
            entry.last_used = Instant::now();
        });
    }
}

/// [`Models::unload`] of `entry`, forgetting its processor fallback unless
/// `keep` (a reload, S-13.39); in one step under the entries' lock.
fn unload_entry(entry: &mut Entry, force: bool, keep: bool) -> Unload {
    match entry.state {
        State::Ready if entry.in_progress > 0 && !force => Unload::Busy(entry.in_progress),
        State::Loading | State::Downloading => {
            entry.cancel = true;
            Unload::Cancel(entry.server.clone())
        }
        _ => {
            let server = entry.server.take();
            entry.state = State::Unloaded;
            if !keep {
                entry.cpu_fallback = None;
            }
            entry.error = None;
            entry.listing = None;
            entry.upstream = None;
            entry.download = None;
            server.map_or(Unload::Nothing, Unload::Stop)
        }
    }
}

/// Whether `entry` occupies room (S-10.11).
fn occupies(entry: &Entry) -> bool {
    matches!(
        entry.state,
        State::Ready | State::Loading | State::Downloading
    )
}

impl Models {
    /// Reads the entries.
    pub(super) fn read<T>(&self, read: impl FnOnce(&[Entry]) -> T) -> T {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        read(&entries)
    }

    /// A receiver that wakes at every change of the states.
    pub(crate) fn changes(&self) -> watch::Receiver<u64> {
        self.0.changes.subscribe()
    }

    /// A load of `name` begins in `state` (`loading`, or `downloading`
    /// first), unless one is running or it is ready: checked and begun at
    /// once, so two loads of one model never start (S-10.4). Whether it
    /// began; a begun load is not cancelled yet.
    pub(crate) fn try_begin(&self, name: &str, state: State) -> bool {
        self.change(name, |entry| begin_entry(entry, state))
    }

    /// `name`, begun `loading`, must first download its files (S-18).
    pub(crate) fn downloading(&self, name: &str) {
        self.change(name, |entry| {
            if entry.state == State::Loading {
                entry.state = State::Downloading;
            }
        });
    }

    /// Whether a model server of `name` has been started and not let go.
    pub(crate) fn has_server(&self, name: &str) -> bool {
        self.read(|entries| {
            entries
                .iter()
                .any(|entry| entry.name == name && entry.server.is_some())
        })
    }

    /// The request that started `name`'s load went away before it finished
    /// (S-1.19): a load still running is cancelled as an unload cancels it
    /// (S-10.9), so a half-started model server is stopped, and it ends
    /// `unloaded` with its loaded bytes at 0.
    pub(crate) fn abandon(&self, name: &str) {
        self.change(name, |entry| {
            if matches!(entry.state, State::Loading | State::Downloading) {
                entry.cancel = true;
                entry.abandoned = true;
            }
        });
    }

    /// Whether an unload has cancelled `name`'s load (S-10.9).
    pub(crate) fn is_cancelled(&self, name: &str) -> bool {
        self.read(|entries| {
            entries
                .iter()
                .any(|entry| entry.name == name && entry.cancel)
        })
    }

    /// `name`'s cancelled load has ended: it is `unloaded` (S-10.9), and
    /// `stopped` says whether a half-started model server was stopped (for
    /// `was_loaded`, S-10.8). Its loaded bytes are kept (S-10.22), or are 0
    /// when the request that started it went away (S-1.19).
    pub(crate) fn cancelled(&self, name: &str, stopped: bool) {
        self.change(name, |entry| {
            if entry.abandoned {
                entry.bytes.0 = 0;
                entry.abandoned = false;
            }
            entry.state = State::Unloaded;
            entry.error = None;
            entry.listing = None;
            entry.server = None;
            entry.upstream = None;
            entry.download = None;
            entry.cancel = false;
            entry.cancel_stopped = stopped;
            entry.cpu_fallback = None;
        });
    }

    /// Whether `name`'s last cancelled load stopped a model server; told
    /// once.
    pub(crate) fn take_cancel_stopped(&self, name: &str) -> bool {
        self.change(name, |entry| std::mem::take(&mut entry.cancel_stopped))
    }

    /// `name`'s load starts with `total` bytes to load (S-10.22).
    pub(crate) fn load_bytes(&self, name: &str, total: u64) {
        self.change(name, |entry| entry.bytes = (0, total));
    }

    /// `name`, loading, has `loaded` bytes in memory (S-1.11).
    pub(crate) fn loaded_bytes(&self, name: &str, loaded: u64) {
        self.change(name, |entry| {
            if entry.state == State::Loading {
                entry.bytes.0 = entry.bytes.0.max(loaded);
            }
        });
    }

    /// The loads fetching files right now (S-18.16): `downloading`, with
    /// bytes still to come (or not known yet), in the models' order.
    pub(crate) fn fetching(&self) -> Vec<Fetching> {
        self.read(|entries| {
            entries
                .iter()
                .filter(|entry| entry.state == State::Downloading)
                .filter(|entry| entry.download.is_none_or(|(done, total)| done < total))
                .map(|entry| {
                    let (done, total) = entry.download.unwrap_or((0, 0));
                    Fetching {
                        name: entry.name.clone(),
                        done,
                        total,
                        since: entry.fetching_since.unwrap_or_else(Instant::now),
                    }
                })
                .collect()
        })
    }

    /// `name`'s load progress, if the Gateway knows it.
    pub(crate) fn progress(&self, name: &str) -> Option<LoadProgress> {
        self.read(|entries| {
            let entry = entries.iter().find(|entry| entry.name == name)?;
            let (loaded, total) = match entry.state {
                State::Downloading => entry.download.unwrap_or((0, 0)),
                _ => entry.bytes,
            };
            Some(LoadProgress {
                state: entry.state,
                error: entry.error.clone(),
                loaded,
                total,
            })
        })
    }

    /// The context `name`'s model server runs with, if it is ready and
    /// that is known (S-10.25).
    pub(crate) fn context(&self, name: &str) -> Option<u32> {
        self.read(|entries| {
            entries
                .iter()
                .find(|entry| entry.name == name && entry.state == State::Ready)
                .and_then(|entry| entry.listing.as_ref())
                .and_then(|listing| listing.context)
        })
    }

    /// The load report's `memory_warning` of `name` while it is ready
    /// (S-12.37): S-11.4's note on a model's own limit below 32,768 tokens
    /// (D-122), then S-17.7's notice when its load read without a refused
    /// token, one space between; `None` when there is neither.
    pub(crate) fn memory_warning(&self, name: &str) -> Option<String> {
        let (own_limit, without) = self.read(|entries| {
            entries
                .iter()
                .find(|entry| entry.name == name && entry.state == State::Ready)
                .map(|entry| {
                    let limit = entry.listing.as_ref().and_then(|listing| listing.own_limit);
                    (limit, entry.read_without_token)
                })
        })?;
        let notes: Vec<String> = own_limit
            .map(crate::library::short_context_note)
            .into_iter()
            .chain(without.then(|| super::READ_WITHOUT_TOKEN.to_owned()))
            .collect();
        (!notes.is_empty()).then(|| notes.join(" "))
    }

    /// `name`'s load read its files without a refused token (S-17.7),
    /// noted until its next load.
    pub(crate) fn read_without_token(&self, name: &str) {
        self.change(name, |entry| entry.read_without_token = true);
    }

    /// A request on `name` is in progress until what this gives is dropped
    /// (S-10.10).
    pub(crate) fn request(&self, name: &str) -> InProgress {
        self.change(name, |entry| {
            entry.in_progress += 1;
            entry.last_used = Instant::now();
        });
        InProgress {
            models: self.clone(),
            name: name.to_owned(),
        }
    }

    /// The requests in progress on every local model (S-13.25).
    pub(crate) fn answering(&self) -> usize {
        self.read(|entries| entries.iter().map(|entry| entry.in_progress).sum())
    }

    /// The names of the models that occupy room: `ready`, `loading` or
    /// `downloading` (S-10.11), whose model servers an update or switch
    /// stops (S-13.25, S-13.33).
    pub(crate) fn occupying_names(&self) -> Vec<String> {
        self.read(|entries| {
            entries
                .iter()
                .filter(|entry| occupies(entry))
                .map(|entry| entry.name.clone())
                .collect()
        })
    }

    /// An unload of `name` (S-10.8): a ready model is taken out of service
    /// unless it is answering requests and `force` is false; a load is
    /// cancelled (S-10.9); anything else becomes `unloaded`. Unless
    /// refused, it also ends every load route call under way for it (the
    /// conductor's ruling, 19.7 review).
    pub(crate) fn unload(&self, name: &str, force: bool) -> Unload {
        self.change(name, |entry| {
            let unloaded = unload_entry(entry, force, false);
            if !matches!(unloaded, Unload::Busy(_)) {
                entry.remembered.cancel_calls();
            }
            unloaded
        })
    }

    /// An unload of `name` made only while it is idle, in one step under
    /// the states' lock (S-19.2): `None`, nothing changed, while it is
    /// loading or answering requests; else what the unload found (a model
    /// the states never knew is not added).
    pub(crate) fn unload_if_idle(&self, name: &str) -> Option<Unload> {
        let unloaded = {
            let mut entries = self
                .0
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let Some(entry) = entries.iter_mut().find(|entry| entry.name == name) else {
                return Some(Unload::Nothing);
            };
            match entry.state {
                State::Loading | State::Downloading => return None,
                State::Ready if entry.in_progress > 0 => return None,
                _ => unload_entry(entry, false, false),
            }
        };
        self.woken();
        Some(unloaded)
    }

    /// [`Self::unload`] for a reload by the load route (S-10.7), which
    /// keeps a processor fallback (S-13.39).
    pub(crate) fn unload_keeping_fallback(&self, name: &str) -> Unload {
        self.change(name, |entry| unload_entry(entry, false, true))
    }

    /// The load report's `cpu_fallback` of `name` (S-13.40): why it runs
    /// on the processor, while it is ready.
    pub(crate) fn cpu_fallback(&self, name: &str) -> Option<Reason> {
        self.read(|entries| {
            entries
                .iter()
                .find(|entry| entry.name == name && entry.state == State::Ready)
                .and_then(|entry| entry.cpu_fallback)
        })
    }

    /// Why `name` ran on the processor, kept until it is unloaded or a load
    /// fails (S-13.39).
    pub(crate) fn kept_fallback(&self, name: &str) -> Option<Reason> {
        self.read(|entries| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .and_then(|entry| entry.cpu_fallback)
        })
    }

    /// `name` runs on the processor for `reason` (S-13.39).
    pub(crate) fn fell_back(&self, name: &str, reason: Reason) {
        self.change(name, |entry| entry.cpu_fallback = Some(reason));
    }

    /// `name` no longer keeps a processor fallback (S-13.39).
    pub(crate) fn forget_fallback(&self, name: &str) {
        self.change(name, |entry| entry.cpu_fallback = None);
    }

    /// How many models other than `name` occupy room: `ready`, `loading`
    /// or `downloading` (S-10.11).
    pub(crate) fn occupying(&self, name: &str) -> usize {
        self.read(|entries| {
            entries
                .iter()
                .filter(|entry| entry.name != name && occupies(entry))
                .count()
        })
    }

    /// Takes out of service the least recently used model other than
    /// `name` that is ready and answering nothing (S-10.11): its name and
    /// its model server, which is to be stopped. `None` when there is none.
    pub(crate) fn evict(&self, name: &str) -> Option<(String, Arc<Server>)> {
        let evicted = {
            let mut entries = self
                .0
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let entry = entries
                .iter_mut()
                .filter(|entry| {
                    entry.name != name
                        && entry.state == State::Ready
                        && entry.in_progress == 0
                        && entry.server.is_some()
                })
                .min_by_key(|entry| entry.last_used)?;
            let server = entry.server.take()?;
            entry.state = State::Unloaded;
            entry.cpu_fallback = None;
            entry.listing = None;
            entry.upstream = None;
            (entry.name.clone(), server)
        };
        self.woken();
        Some(evicted)
    }
}

/// [`Models::try_begin`] on `entry`: whether it began.
pub(super) fn begin_entry(entry: &mut Entry, state: State) -> bool {
    if matches!(
        entry.state,
        State::Ready | State::Loading | State::Downloading
    ) {
        return false;
    }
    // Loading a model whose server died is a restart (S-1.17).
    if entry.state == State::Failed && entry.error.as_deref() == Some(super::DIED) {
        entry.restarts = entry.restarts.saturating_add(1);
    }
    entry.state = state;
    entry.error = None;
    entry.read_without_token = false;
    entry.listing = None;
    entry.server = None;
    entry.upstream = None;
    entry.download = None;
    entry.waiting = false;
    entry.cancel = false;
    entry.cancel_stopped = false;
    entry.abandoned = false;
    true
}

#[cfg(test)]
#[path = "usage-tests.rs"]
mod tests;
