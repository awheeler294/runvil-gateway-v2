//! A known model as a request finds it (S-10.3), and what started its load.

use super::{State, Upstream};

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
