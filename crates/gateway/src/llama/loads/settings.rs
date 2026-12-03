//! The `[local]` loading keys in effect (S-2.23): read at start, replaced
//! at each apply, and read by the loads that follow. They act from
//! milestones 24.4
//! (`load_on_request`) and 24.6 (the idle keys); `max_loaded_models` and
//! `co_residency` act since 24.3 ([`super::room`]); the rest are only kept
//! and shown in `GET /admin/status` (S-10.24) until then.

use super::Loads;
use crate::settings::Loading;

impl Loads {
    /// Takes the loading keys `loading` from now on (start-up, an apply).
    pub(crate) fn set_loading(&self, loading: Loading) {
        *self
            .loading
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = loading;
    }

    /// The loading keys in effect now.
    pub(crate) fn loading(&self) -> Loading {
        *self
            .loading
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
#[path = "settings-tests.rs"]
mod tests;
