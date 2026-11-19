//! The local models' states (S-10.1) and what `GET /v1/models` lists
//! (S-9.1, S-9.2, S-9.5, C-5.1, C-5.2).
//!
//! Every `[[local_model]]` entry starts `unloaded`. A start-up load moves
//! its model through `downloading` (Hugging Face models, S-18) and
//! `loading` to `ready`, or to `failed` with the reason; a ready model whose
//! model server dies is `failed` too (S-1.18). Only `ready` models with a
//! known context are listed, in the entries' order, one entry per name.
//! Clones share the states.

mod routes;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;

use super::server::Server;
use super::template::{Template, Thinking};

/// The error of a ready model whose model server died (S-1.18).
pub(crate) const DIED: &str = "llama-server exited unexpectedly; the next request starts it again";

/// Above this many bytes the list leaves out the fields beyond the
/// contract's (S-9.5).
const EXTRAS_LIMIT: usize = 48 * 1024;

/// The most Workshop's discovery proof reads of the list (C-2.2, S-9.5).
const DISCOVERY_LIMIT: usize = 65_536;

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

/// What a ready model's list entry needs, read when it loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Listing {
    /// The context its model server runs with; `None` when not known, and
    /// then it is not listed (C-5.2).
    pub(crate) context: Option<u32>,
    /// `thinking` (S-6.21).
    pub(crate) thinking: Thinking,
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
}

/// A known model as a request finds it (S-10.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// Its state.
    pub(crate) state: State,
    /// How to reach it, when it is ready.
    pub(crate) upstream: Option<Upstream>,
    /// While it downloads: the bytes done and the total, once known.
    pub(crate) download: Option<(u64, u64)>,
    /// Whether it is `unloaded` waiting for its turn in the start-up
    /// profile's load (S-1.2).
    pub(crate) waiting: bool,
}

#[derive(Debug)]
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
}

#[derive(Debug)]
struct Shared {
    entries: Mutex<Vec<Entry>>,
    /// The Gateway's start time in Unix seconds (`created`, S-9.2).
    created: u64,
    /// Set by the stop sequence: no more loads.
    stopping: AtomicBool,
    /// Whether the list's size warning was written (once per start, S-9.5).
    warned: AtomicBool,
}

/// The local models' states; clones share them.
#[derive(Debug, Clone)]
pub(crate) struct Models(Arc<Shared>);

/// One entry of the list, in S-9.2's order.
#[derive(Serialize)]
struct ListEntry<'a> {
    id: &'a str,
    object: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    created: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    owned_by: Option<&'static str>,
    kind: &'static str,
    description: &'static str,
    context: u32,
    thinking: Thinking,
    images: bool,
    parallel_tool_calls: bool,
}

/// The list (C-5.1).
#[derive(Serialize)]
struct List<'a> {
    object: &'static str,
    data: Vec<ListEntry<'a>>,
}

impl Models {
    /// The models `names` (the `[[local_model]]` entries, in order; a
    /// repeated name counts once), all `unloaded`; `created` is the
    /// Gateway's start time in Unix seconds.
    pub(crate) fn new(names: impl IntoIterator<Item = String>, created: u64) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        for name in names {
            if !entries.iter().any(|entry| entry.name == name) {
                entries.push(Entry {
                    name,
                    state: State::Unloaded,
                    error: None,
                    listing: None,
                    server: None,
                    upstream: None,
                    download: None,
                    waiting: false,
                });
            }
        }
        Self(Arc::new(Shared {
            entries: Mutex::new(entries),
            created,
            stopping: AtomicBool::new(false),
            warned: AtomicBool::new(false),
        }))
    }

    /// Runs `change` on `name`'s entry, adding it first if it is missing.
    fn change(&self, name: &str, change: impl FnOnce(&mut Entry)) {
        let mut entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !entries.iter().any(|entry| entry.name == name) {
            entries.push(Entry {
                name: name.to_owned(),
                state: State::Unloaded,
                error: None,
                listing: None,
                server: None,
                upstream: None,
                download: None,
                waiting: false,
            });
        }
        if let Some(entry) = entries.iter_mut().find(|entry| entry.name == name) {
            change(entry);
        }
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
            .find(|entry| entry.name == name)
            .map(|entry| Found {
                state: entry.state,
                upstream: entry.upstream.clone(),
                download: entry.download,
                waiting: entry.waiting,
            })
    }

    /// The names of every model the Gateway knows, in order.
    pub(crate) fn names(&self) -> Vec<String> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries.iter().map(|entry| entry.name.clone()).collect()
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
            .filter(|entry| entry.state == State::Ready && entry.upstream.is_some())
            .map(|entry| entry.name.clone())
            .collect()
    }

    /// `name`'s files are being fetched.
    pub(crate) fn downloading(&self, name: &str) {
        self.set(name, State::Downloading);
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
    /// `upstream`.
    pub(crate) fn ready(&self, name: &str, listing: Listing, upstream: Upstream) {
        self.change(name, |entry| {
            entry.state = State::Ready;
            entry.error = None;
            entry.listing = Some(listing);
            entry.upstream = Some(upstream);
            entry.download = None;
            entry.waiting = false;
        });
    }

    /// `name`'s load failed with `error`.
    pub(crate) fn failed(&self, name: &str, error: &str) {
        self.set(name, State::Failed);
        self.change(name, |entry| entry.error = Some(error.to_owned()));
    }

    /// `name`'s model server `server` died while ready (S-1.18); nothing
    /// changes when `name` has moved on to another server.
    pub(crate) fn died(&self, name: &str, server: &Arc<Server>) {
        self.change(name, |entry| {
            if entry
                .server
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, server))
            {
                entry.state = State::Failed;
                entry.error = Some(DIED.to_owned());
                entry.listing = None;
                entry.server = None;
                entry.upstream = None;
            }
        });
    }

    /// `name`'s state and error.
    #[cfg(test)]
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

    /// The ready models with their listings, in order: what the list holds.
    fn listed(&self) -> Vec<(String, u32, Thinking)> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .filter(|entry| entry.state == State::Ready)
            .filter_map(|entry| {
                let listing = entry.listing?;
                Some((entry.name.clone(), listing.context?, listing.thinking))
            })
            .collect()
    }

    /// The `id`s `GET /v1/models` lists now, in its order (`models`,
    /// S-10.24).
    pub(crate) fn listed_ids(&self) -> Vec<String> {
        self.listed().into_iter().map(|(name, _, _)| name).collect()
    }

    /// The body of `GET /v1/models` (C-5.1, S-9.1, S-9.2): the extra fields
    /// left out when it would be over 48 KiB, and a warning, once per
    /// start, when it is still over 64 KiB (S-9.5).
    pub(crate) fn list_body(&self) -> Vec<u8> {
        let listed = self.listed();
        let body = |extras: bool| {
            let data = listed
                .iter()
                .map(|(name, context, thinking)| ListEntry {
                    id: name,
                    object: "model",
                    created: extras.then_some(self.0.created),
                    owned_by: extras.then_some("runvil-gateway"),
                    kind: "chat",
                    description: "",
                    context: *context,
                    thinking: *thinking,
                    images: false,
                    parallel_tool_calls: false,
                })
                .collect();
            serde_json::to_vec(&List {
                object: "list",
                data,
            })
            .unwrap_or_default()
        };
        let full = body(true);
        if full.len() <= EXTRAS_LIMIT {
            return full;
        }
        let small = body(false);
        if small.len() > DISCOVERY_LIMIT {
            self.warn_once(small.len());
        }
        small
    }

    /// Warns that the list is `size` bytes, over what the discovery proof
    /// reads, unless that was already done since start (S-9.5); whether it
    /// warned now.
    pub(crate) fn warn_once(&self, size: usize) -> bool {
        if self.0.warned.swap(true, Ordering::Relaxed) {
            return false;
        }
        tracing::warn!(
            "the model list is {size} bytes; Workshop's discovery reads at most {DISCOVERY_LIMIT} bytes of it, so remove some online models or aliases"
        );
        true
    }

    /// Whether the stop sequence has begun.
    pub(crate) fn is_stopping(&self) -> bool {
        self.0.stopping.load(Ordering::Relaxed)
    }

    /// The stop sequence (S-1.24): no more loads, and every model server
    /// stopped, ones still loading included (S-1.20).
    pub(crate) fn stop_all(&self) {
        self.0.stopping.store(true, Ordering::Relaxed);
        let servers: Vec<Arc<Server>> = {
            let entries = self
                .0
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            entries
                .iter()
                .filter_map(|entry| entry.server.clone())
                .collect()
        };
        for server in servers {
            server.stop();
        }
    }
}

#[cfg(test)]
#[path = "models-tests.rs"]
mod tests;
