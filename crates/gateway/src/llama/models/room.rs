//! What making room for a load reads of the models (S-10.11, S-10.12):
//! the other models that occupy room, and taking one out of
//! service. The decision is [`crate::llama::loads`]'s; this only reads and
//! changes the states, one step under their lock.

use std::sync::{Arc, PoisonError};
use std::time::Instant;

use super::usage::occupies;
use super::{Models, State};
use crate::llama::server::Server;

/// A model other than the one loading that occupies room (S-10.11); the
/// default embedding helper never does (S-10.13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Slot {
    /// Its name.
    pub(crate) name: String,
    /// Whether it may be unloaded to make room: `ready`, answering
    /// nothing, with its model server in hand.
    pub(crate) candidate: bool,
    /// When it was last used (S-10.10).
    pub(crate) last_used: Instant,
}

impl Models {
    /// The models other than `name` that occupy room (S-10.11).
    pub(crate) fn room_slots(&self, name: &str) -> Vec<Slot> {
        self.read(|entries| {
            entries
                .iter()
                .filter(|entry| entry.name != name && entry.helper.is_none() && occupies(entry))
                .map(|entry| Slot {
                    name: entry.name.clone(),
                    candidate: entry.state == State::Ready
                        && entry.in_progress == 0
                        && entry.server.is_some(),
                    last_used: entry.last_used,
                })
                .collect()
        })
    }

    /// Takes `name` out of service when it is still a candidate (S-10.11):
    /// its model server, which is to be stopped. `None` when it no longer
    /// is one.
    pub(crate) fn evict_named(&self, name: &str) -> Option<Arc<Server>> {
        let server = {
            let mut entries = self
                .0
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let entry = entries.iter_mut().find(|entry| {
                entry.name == name
                    && entry.state == State::Ready
                    && entry.in_progress == 0
                    && entry.server.is_some()
            })?;
            let server = entry.server.take()?;
            entry.state = State::Unloaded;
            entry.cpu_fallback = None;
            entry.listing = None;
            entry.upstream = None;
            server
        };
        self.woken();
        Some(server)
    }
}

#[cfg(test)]
#[path = "room-tests.rs"]
mod tests;
