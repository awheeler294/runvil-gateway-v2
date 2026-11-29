//! A `[[local_model]]` entry an apply removed (S-10.27): its model can no
//! longer be loaded under that name; if it is loaded, it is unloaded as
//! soon as it has no request in progress, as an unload without `force`, so
//! replies in progress finish; a load in progress is cancelled (S-10.9).
//! Then the name is forgotten. A later apply that adds the entry back
//! stops the wait. Also the load time limits and how model files are held
//! in memory, which an apply changes (S-2.9, S-11.10).

use std::time::Duration;

use super::Loads;
use crate::llama::server::Limits;

impl Loads {
    /// Takes the load time limits `stall` and `max` from the next load on
    /// (S-1.11, S-2.9).
    pub(crate) fn set_load_limits(&self, stall: Duration, max: Duration) {
        *self
            .loader
            .limits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Limits { stall, max };
    }

    /// Takes `[local] pin_in_memory` and `reserve_ram` from the next load
    /// on (an apply, S-2.23, S-11.10).
    pub(crate) fn set_hold(&self, hold: crate::settings::Hold) {
        *self
            .loader
            .hold
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = hold;
    }

    /// Unloads `name`, removed by an apply, once it answers nothing
    /// (S-10.27), then forgets it; stops when an apply adds it back or the
    /// Gateway stops.
    pub(crate) async fn unload_removed(&self, name: &str) {
        let models = &self.loader.models;
        let mut changes = models.changes();
        loop {
            changes.borrow_and_update();
            let back = self
                .library
                .local_models()
                .iter()
                .any(|model| model.name == name);
            if back || models.is_stopping() {
                return;
            }
            match self.unload_known(name, false).await {
                Ok(stopped) => {
                    if stopped {
                        tracing::info!(
                            "model \"{name}\" was removed from the settings and is unloaded"
                        );
                    }
                    models.forget(name);
                    return;
                }
                // Answering: tried again when its requests change.
                Err(_) => {
                    if changes.changed().await.is_err() {
                        return;
                    }
                }
            }
        }
    }
}
