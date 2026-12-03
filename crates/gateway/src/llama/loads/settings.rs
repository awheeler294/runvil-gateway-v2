//! The `[local]` loading keys in effect (S-2.23): read at start, replaced
//! at each apply, and read by the loads that follow: `max_loaded_models`
//! and `co_residency` ([`super::room`]), `load_on_request` (a request that
//! loads) and the idle keys ([`super::idle`], [`super::saves`]); all are
//! shown in `GET /admin/status` (S-10.24).

use super::Loads;
use crate::settings::Loading;

impl Loads {
    /// Takes the loading keys `loading` from now on (start-up, an apply).
    pub(crate) fn set_loading(&self, loading: Loading) {
        let before = std::mem::replace(
            &mut *self
                .loading
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            loading,
        );
        // An apply that changes keeping, the idle time or `load_on_request`
        // deletes the kept save when afterwards keeping is off, the idle
        // time is 0 or requests load nothing (S-10.20).
        let changed = before.idle_unload_save_slots != loading.idle_unload_save_slots
            || before.idle_unload_seconds != loading.idle_unload_seconds
            || before.load_on_request != loading.load_on_request;
        let off = !loading.idle_unload_save_slots
            || loading.idle_unload_seconds == 0
            || !loading.load_on_request;
        if changed && off {
            self.loader.saves.delete();
        }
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
