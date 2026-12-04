//! The settings in effect (feature 26, part 26f): read at start-up, then
//! replaced whole at each apply (S-2.9 step 4) by the settings file as the
//! apply wrote it, except what waits for the next start.
//!
//! What waits for the next start: the settings only a hand edit changes
//! (S-2.11: `bind`, the key, `trust_loopback`, `llama_server_path`,
//! `[hf] base_url`, `cache_dir`), and, until this build makes them take
//! effect while running, the home-network listener (S-2.28), the models
//! folder and the Hugging Face cache (S-2.17) ([`NOT_YET_LIVE`]; the
//! conductor's decision for 13.6). Those keep the
//! values they ran with, and a change to them answers `restart_required`.
//! The Hugging Face token is used from the next request to Hugging Face
//! (S-2.25, milestone 14.7). The scan folders take effect at apply (S-19.15,
//! milestone 16.45). The embedding model takes effect at apply too (S-15.37,
//! milestone 24.11): a helper that no longer matches is removed.

use std::sync::{Arc, PoisonError, RwLock};

use super::Settings;
use super::stage::review::rows::Change;

/// The settings whose changes this build does not yet make take effect
/// while it runs, by the names the review's rows give them (S-2.8): they
/// wait for the next start.
pub(crate) const NOT_YET_LIVE: &[&str] = &[
    "server.lan_access",
    "server.lan_port",
    "local.model_storage_dir",
    "hf.cache_dir",
];

/// Whether `name` (a setting's name in `GET /admin/config`) waits for the
/// next start in this build though the spec has it take effect sooner.
pub(crate) fn not_yet_live(name: &str) -> bool {
    NOT_YET_LIVE.contains(&name)
}

/// Whether the applied change `change` waits for the next start: its
/// `applies` says so (the review's rows count [`NOT_YET_LIVE`] there).
pub(crate) fn waits_for_start(change: &Change) -> bool {
    change.needs_restart()
}

/// The settings in effect; shared, replaced whole at apply.
#[derive(Debug)]
pub(crate) struct Live(RwLock<Arc<Settings>>);

impl Live {
    /// The settings in effect at start-up.
    pub(crate) fn new(settings: Settings) -> Self {
        Self(RwLock::new(Arc::new(settings)))
    }

    /// The settings in effect now.
    pub(crate) fn get(&self) -> Arc<Settings> {
        Arc::clone(&self.0.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Takes `applied`, the settings file as an apply wrote it, into effect:
    /// what waits for the next start keeps its value ([`in_effect`]). The
    /// settings before and after.
    pub(crate) fn apply(&self, applied: Settings) -> (Arc<Settings>, Arc<Settings>) {
        let mut current = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let before = Arc::clone(&current);
        let after = Arc::new(in_effect(&before, applied));
        *current = Arc::clone(&after);
        (before, after)
    }
}

/// The settings in effect after an apply: `applied`, with what waits for
/// the next start as it was in `running`.
pub(crate) fn in_effect(running: &Settings, applied: Settings) -> Settings {
    // The scan folders are taken; the other folders wait for the next start.
    let folders = super::Folders {
        scan_dirs: applied.folders.scan_dirs.clone(),
        scan_subfolders: applied.folders.scan_subfolders.clone(),
        ..running.folders.clone()
    };
    Settings {
        bind: running.bind,
        api_key: running.api_key.clone(),
        trust_loopback: running.trust_loopback,
        home_network: running.home_network,
        llama_server_path: running.llama_server_path.clone(),
        hf_base_url: running.hf_base_url.clone(),
        folders,
        ..applied
    }
}

#[cfg(test)]
#[path = "live-tests.rs"]
mod tests;
