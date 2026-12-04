//! The local models' states (S-10.1) and what `GET /v1/models` lists
//! (S-9.1, S-9.2, S-9.5, C-5.1, C-5.2).
//!
//! Every `[[local_model]]` entry starts `unloaded`. A start-up load moves
//! its model through `downloading` (Hugging Face models, S-18) and
//! `loading` to `ready`, or to `failed` with the reason; a ready model whose
//! model server dies is `failed` too (S-1.18). Only `ready` models with a
//! known context are listed, by their public names, in the library's order,
//! one entry per `id`, with their entries' own fields and what their files
//! said ([`fields`], [`list`]). Clones share the states.

pub(crate) mod fields;
mod found;
mod helper;
mod idle;
mod launched;
pub(crate) mod list;
mod one;
mod remembered;
mod room;
pub(crate) mod router;
mod routes;
pub(crate) mod status;
mod stopping;
mod usage;
mod writing;

pub(crate) use fields::{Fields, FileFacts, ModelKind};
pub(crate) use found::{Found, Starter};
pub(crate) use idle::SaveFacts;
pub(crate) use launched::Launched;
pub(crate) use remembered::Given;
use remembered::Kept;
pub(crate) use room::Slot;
pub(crate) use usage::{InProgress, LoadProgress, Unload};

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use tokio::sync::watch;

use super::server::Server;
use super::template::{Template, Thinking};
use super::words::Cell;

/// The error of a ready model whose model server died (S-1.18).
pub(crate) const DIED: &str = "llama-server exited unexpectedly; the next request starts it again";

/// S-17.7's notice that a load read its public model without a token
/// Hugging Face refused.
pub(crate) const READ_WITHOUT_TOKEN: &str = "Hugging Face rejected the saved token (it may be expired or revoked), so this public model was read without it. Update or clear the token in Settings to keep access to gated and private models.";

/// A local model's state (S-10.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    /// Not loaded.
    Unloaded,
    /// Its files are being fetched (S-18).
    Downloading,
    /// Its model server is starting.
    Loading,
    /// Its model server answered its health check (S-1.10).
    Ready,
    /// Its last load failed, or its model server died while ready.
    Failed,
}

impl State {
    /// Its name (S-10.1).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Unloaded => "unloaded",
            Self::Downloading => "downloading",
            Self::Loading => "loading",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }
}

/// What a ready model's list entry needs, read when it loaded.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Listing {
    /// The context its model server runs with; `None` when not known, and
    /// then it is not listed (C-5.2).
    pub(crate) context: Option<u32>,
    /// `thinking` (S-6.21).
    pub(crate) thinking: Thinking,
    /// For a model found on disk without a `[[local_model]]` entry: its
    /// own context limit, when below the 32,768 tokens Workshop's chat
    /// needs (S-11.4, C-5.3), for its load report's note (S-12.37).
    pub(crate) own_limit: Option<u32>,
    /// Its own fields from its entry (S-9.2).
    pub(crate) fields: Fields,
    /// What its load read of its file (S-9.2, S-9.16).
    pub(crate) file: FileFacts,
}

/// How requests reach a ready model's server (S-1.7, S-4.2), and what its
/// chat template understands (S-6.14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Upstream {
    /// Its port on `127.0.0.1`.
    pub(crate) port: u16,
    /// Its key (`LLAMA_API_KEY`); never logged.
    pub(crate) key: String,
    /// What its reported chat template understands; `None` when it
    /// reported none.
    pub(crate) template: Option<Template>,
    /// Its control words (S-5.23), built on its first chat.
    pub(crate) words: Cell,
}

#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is an independent mark of the model's load"
)]
struct Entry {
    name: String,
    state: State,
    error: Option<String>,
    listing: Option<Listing>,
    server: Option<Arc<Server>>,
    upstream: Option<Upstream>,
    download: Option<(u64, u64)>,
    /// Whether the start-up profile has yet to load it (S-1.2).
    waiting: bool,
    /// Whether an unload asked its load to stop (S-10.9).
    cancel: bool,
    /// Whether its last cancelled load stopped a model server (S-10.8).
    cancel_stopped: bool,
    /// Its requests in progress (S-10.10).
    in_progress: usize,
    /// When it was last used (S-10.10).
    last_used: Instant,
    /// Its load's `bytes_loaded` and `bytes_total` (S-10.22).
    bytes: (u64, u64),
    /// When its load's download first told its progress (S-18.16).
    fetching_since: Option<Instant>,
    /// How many times its model server was started again after dying
    /// (S-1.17).
    restarts: u32,
    /// Whether the start-up profile began its latest load (S-10.3).
    started_up: bool,
    /// Whether a request began its latest load (S-10.16).
    requested: bool,
    /// Whether the request that started its load went away (S-1.19).
    abandoned: bool,
    /// Why it runs on the processor, kept until unloaded (S-13.39).
    cpu_fallback: Option<super::fallback::Reason>,
    /// How its model server was last started (S-10.7).
    launched: Option<Launched>,
    /// Removed by an apply, waiting to be unloaded (S-10.27): not found.
    removed: bool,
    /// Whether its load read without a refused token (S-17.7).
    read_without_token: bool,
    /// What load route calls left behind (S-10.6).
    remembered: Kept,
    /// For the default embedding helper (S-15.37): its fixed `--n-gpu-layers`.
    helper: Option<i64>,
    /// A helper an apply replaced and that is still going (with `removed`).
    replaced: bool,
}

impl Entry {
    /// `name`, `unloaded`, never used.
    fn new(name: String) -> Self {
        Self {
            name,
            state: State::Unloaded,
            error: None,
            listing: None,
            server: None,
            upstream: None,
            download: None,
            waiting: false,
            cancel: false,
            cancel_stopped: false,
            in_progress: 0,
            last_used: Instant::now(),
            bytes: (0, 0),
            fetching_since: None,
            restarts: 0,
            started_up: true,
            requested: false,
            abandoned: false,
            cpu_fallback: None,
            launched: None,
            removed: false,
            read_without_token: false,
            remembered: Kept::default(),
            helper: None,
            replaced: false,
        }
    }
}

#[derive(Debug)]
struct Shared {
    entries: Mutex<Vec<Entry>>,
    /// Counts every change of the entries, so a waiter can wake (S-10.4).
    changes: watch::Sender<u64>,
    /// The Gateway's start time in Unix seconds (`created`, S-9.2).
    created: u64,
    /// Set by the stop sequence: no more loads.
    stopping: AtomicBool,
    /// The model server starts under way, for the stop sequence.
    starts: stopping::Starts,
    /// Whether the list's size warning was written (once per start, S-9.5).
    warned: AtomicBool,
}

/// The local models' states; clones share them.
#[derive(Debug, Clone)]
pub(crate) struct Models(Arc<Shared>);

impl Models {
    /// The models `names` (the `[[local_model]]` entries, in order; a
    /// repeated name counts once), all `unloaded`; `created` is the
    /// Gateway's start time in Unix seconds.
    pub(crate) fn new(names: impl IntoIterator<Item = String>, created: u64) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        for name in names {
            if !entries.iter().any(|entry| entry.name == name) {
                entries.push(Entry::new(name));
            }
        }
        Self(Arc::new(Shared {
            entries: Mutex::new(entries),
            changes: watch::Sender::new(0),
            created,
            stopping: AtomicBool::new(false),
            starts: stopping::Starts::default(),
            warned: AtomicBool::new(false),
        }))
    }

    /// Runs `change` on `name`'s entry, adding it first if it is missing,
    /// and wakes the waiters; what `change` gives.
    fn change<T: Default>(&self, name: &str, change: impl FnOnce(&mut Entry) -> T) -> T {
        let changed = {
            let mut entries = self
                .0
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if !entries.iter().any(|entry| entry.name == name) {
                entries.push(Entry::new(name.to_owned()));
            }
            entries
                .iter_mut()
                .find(|entry| entry.name == name)
                .map(change)
        };
        self.woken();
        changed.unwrap_or_default()
    }

    /// Wakes whoever waits for a change of the states.
    fn woken(&self) {
        self.0
            .changes
            .send_modify(|count| *count = count.wrapping_add(1));
    }

    /// Moves `name` to `state`, clearing its error, listing, server, address,
    /// download progress and wait for its start-up turn.
    fn set(&self, name: &str, state: State) {
        self.change(name, |entry| {
            entry.state = state;
            entry.error = None;
            entry.listing = None;
            entry.server = None;
            entry.upstream = None;
            entry.download = None;
            entry.waiting = false;
        });
    }

    /// The start-up profile will load the known models among `names`, in
    /// turn (S-1.2): until a model's turn has begun, it is `unloaded`
    /// waiting for it.
    pub(crate) fn waiting_for_start_up(&self, names: &[String]) {
        let mut entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for entry in entries.iter_mut() {
            if entry.state == State::Unloaded && names.contains(&entry.name) {
                entry.waiting = true;
            }
        }
        drop(entries);
        self.woken();
    }

    /// The start-up profile does not load `name` after all.
    pub(crate) fn not_waiting(&self, name: &str) {
        self.change(name, |entry| entry.waiting = false);
    }

    /// `done` of `total` bytes of `name`'s files are on the computer while
    /// it downloads (S-18.34).
    pub(crate) fn download_progress(&self, name: &str, done: u64, total: u64) {
        self.change(name, |entry| {
            if entry.state == State::Downloading {
                // Each load's download starts with no progress told.
                if entry.download.is_none() {
                    entry.fetching_since = Some(Instant::now());
                }
                entry.download = Some((done, total));
            }
        });
    }

    /// The model named exactly `name` (letter case counts), if the Gateway
    /// knows it.
    pub(crate) fn find(&self, name: &str) -> Option<Found> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .find(|entry| entry.name == name && !entry.removed)
            .map(|entry| Found {
                state: entry.state,
                upstream: entry.upstream.clone(),
                download: entry.download,
                waiting: entry.waiting,
                started_up: entry.started_up,
                parallel_tool_calls: entry
                    .listing
                    .as_ref()
                    .and_then(|listing| listing.fields.parallel_tool_calls),
            })
    }

    /// The names of every model the Gateway knows, in order.
    pub(crate) fn names(&self) -> Vec<String> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .filter(|entry| !entry.removed)
            .map(|entry| entry.name.clone())
            .collect()
    }

    /// The names of the models whose model server is running and ready.
    pub(crate) fn running(&self) -> Vec<String> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .filter(|entry| {
                entry.state == State::Ready && entry.upstream.is_some() && !entry.removed
            })
            .map(|entry| entry.name.clone())
            .collect()
    }

    /// `name`'s model server is starting.
    pub(crate) fn loading(&self, name: &str) {
        self.set(name, State::Loading);
    }

    /// `name`'s model server process `server` has started, so the stop
    /// sequence reaches it, ready or not.
    pub(crate) fn started(&self, name: &str, server: &Arc<Server>) {
        self.change(name, |entry| entry.server = Some(Arc::clone(server)));
    }

    /// `name` is ready, listed with `listing` and reached through
    /// `upstream`, with all its bytes loaded (S-10.22); unless an unload has
    /// cancelled its load (S-10.9): then nothing changes and it says so.
    pub(crate) fn ready(&self, name: &str, listing: Listing, upstream: Upstream) -> bool {
        self.change(name, |entry| {
            if entry.cancel {
                return false;
            }
            entry.state = State::Ready;
            entry.error = None;
            entry.listing = Some(listing);
            entry.upstream = Some(upstream);
            entry.download = None;
            entry.waiting = false;
            entry.bytes.0 = entry.bytes.1;
            entry.last_used = Instant::now();
            true
        })
    }

    /// `name`'s load failed with `error`.
    pub(crate) fn failed(&self, name: &str, error: &str) {
        self.set(name, State::Failed);
        self.change(name, |entry| entry.error = Some(error.to_owned()));
    }

    /// `name`'s model server `server` died while ready (S-1.18); nothing
    /// changes when `name` has moved on to another server. Whether it
    /// changed.
    pub(crate) fn died(&self, name: &str, server: &Arc<Server>) -> bool {
        self.change(name, |entry| {
            let current = entry
                .server
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, server));
            if current {
                entry.state = State::Failed;
                entry.error = Some(DIED.to_owned());
                entry.listing = None;
                entry.server = None;
                entry.upstream = None;
            }
            current
        })
    }

    /// Whether `name`'s model server died while ready and has not been
    /// started again (S-1.18).
    pub(crate) fn has_died(&self, name: &str) -> bool {
        self.state(name)
            .is_some_and(|(state, error)| state == State::Failed && error.as_deref() == Some(DIED))
    }

    /// The model server of the ready model `name` when it has exited
    /// without being stopped and that is not yet noticed (S-1.17).
    pub(crate) fn unnoticed_exit(&self, name: &str) -> Option<Arc<Server>> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let entry = entries.iter().find(|entry| entry.name == name)?;
        let server = entry
            .server
            .as_ref()
            .filter(|_| entry.state == State::Ready)?;
        (server.exited().is_some() && !server.was_stopped()).then(|| Arc::clone(server))
    }

    /// How many times `name`'s model server was started again after dying
    /// (S-1.17); shown once `/admin/status` has `local_models` (S-10.25).
    #[cfg(test)]
    pub(crate) fn restarts(&self, name: &str) -> u32 {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .find(|entry| entry.name == name)
            .map_or(0, |entry| entry.restarts)
    }

    /// `name`'s state and error.
    pub(crate) fn state(&self, name: &str) -> Option<(State, Option<String>)> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| (entry.state, entry.error.clone()))
    }

    /// The names of the models `downloading` or `loading`, for
    /// `loading_models` (S-10.24).
    pub(crate) fn loading_names(&self) -> Vec<String> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .filter(|entry| matches!(entry.state, State::Downloading | State::Loading))
            .map(|entry| entry.name.clone())
            .collect()
    }
}

#[cfg(test)]
#[path = "models-tests.rs"]
mod tests;
