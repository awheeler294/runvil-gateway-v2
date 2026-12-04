//! A known model as a request finds it (S-10.3), and what started its load.

use std::sync::PoisonError;

use super::{ModelKind, Models, State, Upstream};

/// What began a load (S-10.3, S-10.16): the start-up profile, a load route
/// (`POST /admin/load-model`, `POST /models/load`) or a request that names
/// the model, a restart of a dead model server included (S-1.17). In
/// memory only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Starter {
    /// The start-up profile.
    StartUp,
    /// A load route.
    Route,
    /// A request.
    Request,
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
    /// Its entry's own `parallel_tool_calls`, as listed now (S-5.13,
    /// S-9.2); `None` when it sets none or is not listed.
    pub(crate) parallel_tool_calls: Option<bool>,
    /// Whether the start-up profile began its latest load (S-10.3); a
    /// request never joins or starts one of those. In memory only.
    pub(crate) started_up: bool,
}

impl Models {
    /// The kind of the local model `name` as listed while it is ready (its
    /// file read at the load, S-9.16); `None` when it was never listed.
    pub(crate) fn listed_kind(&self, name: &str) -> Option<ModelKind> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .find(|entry| entry.name == name && !entry.removed)
            .and_then(|entry| entry.listing.as_ref().map(|listing| listing.fields.kind))
    }
}
