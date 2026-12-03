//! Idle unload (S-10.14 to S-10.17) and the saving of conversations before
//! it (S-10.18, S-10.21), by a watcher that checks every 15 seconds (every
//! half of the idle time when that is shorter; every second while the idle
//! time that applies is 0, when it reads the settings again).
//!
//! The idle time that applies is `[local] idle_unload_seconds`, but 0 while
//! `pin_in_memory` is on or `load_on_request` is off (S-10.15). A due model
//! is saved (when keeping is on and the rules and checks allow it), then
//! unloaded as an ordinary unload without `force`, only if it is still due
//! after the save with the settings as they are by then; else the save is
//! deleted and it stays. The check itself ([`Loads::idle_check`]) takes no
//! clock of its own: a test moves a model's last-used time back instead.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::save_check::{allowed, estimate, limit, not_saved};
use super::saves::{self, Fingerprint, Kept};
use super::{Loads, stop};
use crate::library::gguf::Header;
use crate::llama::models::{SaveFacts, Starter, Unload};
use crate::settings::Loading;

/// How long what a save reads off the disk may take (S-8.5, R-7).
const READ_LIMIT: Duration = Duration::from_secs(60);

/// What a save reads off the disk, in one blocking job: the model file's
/// header, the fingerprint and the free space of the save folder.
pub(super) struct Prepared {
    header: Option<Header>,
    fingerprint: Fingerprint,
    free: Option<u64>,
}

/// A reader of what the save of a model needs of the disk.
pub(super) type Prepare = Arc<dyn Fn(&str, &SaveFacts) -> Prepared + Send + Sync>;

/// The blocking read.
pub(super) fn prepare(name: &str, facts: &SaveFacts) -> Prepared {
    let fingerprint = Fingerprint::of(name, &facts.file, &facts.program, &facts.args);
    Prepared {
        header: crate::library::gguf::read(&facts.file),
        free: fingerprint.folder().and_then(crate::system::free_space),
        fingerprint,
    }
}

/// How often the watcher checks while idle unload applies (S-10.14).
const CHECK_EVERY: Duration = Duration::from_secs(15);

/// The idle time that applies, in seconds (S-10.15): 0 with `pinned`
/// (`pin_in_memory`) or without `load_on_request`.
pub(super) fn idle_time(loading: &Loading, pinned: bool) -> u64 {
    if pinned || !loading.load_on_request {
        return 0;
    }
    loading.idle_unload_seconds
}

/// How long the watcher waits before its next check when the idle time
/// that applies is `idle` seconds (S-10.14).
pub(super) fn wait_for(idle: u64) -> Duration {
    if idle == 0 {
        return Duration::from_secs(1);
    }
    CHECK_EVERY.min(Duration::from_millis(idle.saturating_mul(500)))
}

/// What began a load: a load route call has a number, a request's load has
/// none (S-10.16).
pub(super) fn starter(call: Option<u64>) -> Starter {
    if call.is_some() {
        Starter::Route
    } else {
        Starter::Request
    }
}

impl Loads {
    /// The keys in effect and the idle time that applies now.
    fn idle_now(&self) -> (Loading, u64) {
        let loading = self.loading();
        let pinned = self.loader.hold_now().pin_in_memory;
        let idle = idle_time(&loading, pinned);
        (loading, idle)
    }

    /// Drops the kept save: clearing the working files (S-19.38).
    pub(crate) fn drop_kept_save(&self) {
        self.loader.saves.delete();
    }

    /// Keeps `kept` as the one save (S-10.20), for tests.
    #[cfg(test)]
    pub(super) fn keep_save(&self, kept: Kept) {
        self.loader.saves.keep(kept);
    }

    /// Whether a save is kept.
    #[cfg(test)]
    pub(super) fn kept_save(&self) -> bool {
        self.loader.saves.is_kept()
    }

    /// Starts the watcher on the running async runtime; it ends when the
    /// Gateway stops.
    pub(crate) fn watch_idle(self: &Arc<Self>) {
        let loads = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                let (_, idle) = loads.idle_now();
                tokio::time::sleep(wait_for(idle)).await;
                if loads.loader.models.is_stopping() {
                    return;
                }
                loads.idle_check().await;
            }
        });
    }

    /// One check: unloads every model due for idle unload; the names of
    /// those unloaded (S-10.14).
    pub(crate) async fn idle_check(self: &Arc<Self>) -> Vec<String> {
        self.idle_check_with(&(Arc::new(prepare) as Prepare), READ_LIMIT)
            .await
    }

    /// [`Self::idle_check`] reading what a save needs of the disk with
    /// `prepare`, within `limit`.
    pub(super) async fn idle_check_with(
        self: &Arc<Self>,
        prepare: &Prepare,
        limit: Duration,
    ) -> Vec<String> {
        let (loading, idle) = self.idle_now();
        let due = self.loader.models.idle_models(
            Duration::from_secs(idle),
            loading.idle_unload_requested_only,
        );
        let mut unloaded = Vec::new();
        for name in due {
            if self.idle_unload(&name, prepare, limit).await {
                unloaded.push(name);
            }
        }
        unloaded
    }

    /// Saves the conversations of `name` if wanted, then unloads it if it
    /// is still due (S-10.18); whether it was unloaded. The save is kept
    /// before the unload, so that a load right after it finds the save,
    /// and a delete that happened since the save began wins (S-10.20).
    async fn idle_unload(self: &Arc<Self>, name: &str, prepare: &Prepare, limit: Duration) -> bool {
        let (models, saves) = (&self.loader.models, &self.loader.saves);
        let checked = Instant::now();
        let since = saves.generation();
        let made = if self.loading().idle_unload_save_slots {
            self.saved(name, checked, (prepare, limit)).await
        } else {
            None
        };
        // The settings as they are now, after the save.
        let (loading, idle) = self.idle_now();
        let (due, only) = (
            Duration::from_secs(idle),
            loading.idle_unload_requested_only,
        );
        let token = match made {
            Some(kept) if loading.idle_unload_save_slots && models.is_due(name, due, only) => {
                saves.keep_since(kept, since)
            }
            Some(kept) => {
                kept.delete_files();
                None
            }
            None => None,
        };
        let Some((unload, seconds)) = models.unload_if_due(name, due, only) else {
            if let Some(token) = token {
                saves.withdraw(token);
            }
            return false;
        };
        if let Unload::Stop(server) = unload {
            stop(server).await;
        }
        tracing::info!("model \"{name}\": unloaded after {seconds} s idle");
        true
    }

    /// The save of `name`'s conversations, when the rules and checks allow
    /// it and a slot was saved (S-10.18, S-10.21); `checked` is when it
    /// was found due. What it reads off the disk is one blocking job that
    /// `prepare` does within `within` (R-7): past it nothing is saved.
    async fn saved(
        &self,
        name: &str,
        checked: Instant,
        (prepare, within): (&Prepare, Duration),
    ) -> Option<Kept> {
        let models = &self.loader.models;
        let facts = models.save_facts(name)?;
        let (job, owned, wanted) = (Arc::clone(prepare), name.to_owned(), facts.clone());
        let read = tokio::task::spawn_blocking(move || job(&owned, &wanted));
        let Ok(Ok(Prepared {
            header,
            fingerprint,
            free,
        })) = tokio::time::timeout(within, read).await
        else {
            tracing::warn!(
                "model \"{name}\": reading its file for the save took too long; its conversations are not saved"
            );
            return None;
        };
        if let Some(reason) = not_saved(&facts.args, header.as_ref()) {
            tracing::info!("model \"{name}\": its conversations are not saved: {reason}");
            return None;
        }
        let folder = fingerprint.folder()?.to_path_buf();
        let estimate = header
            .as_ref()
            .and_then(|header| estimate(header, &facts.args, facts.context));
        let limit = limit(std::env::var("RUNVIL_SLOT_SAVE_MAX_BYTES").ok().as_deref());
        if let Err(reason) = allowed(estimate, limit, free) {
            tracing::info!("model \"{name}\": its conversations are not saved: {reason}");
            return None;
        }
        let quiet = || models.quiet_since(name, checked);
        let slots = saves::save(
            (facts.port, &facts.key),
            &folder,
            &quiet,
            (saves::ANSWER, limit),
        )
        .await;
        if slots.is_empty() {
            return None;
        }
        Some(Kept {
            fingerprint,
            folder,
            slots,
        })
    }
}

#[cfg(test)]
#[path = "idle-races-tests.rs"]
mod races;
#[cfg(test)]
#[path = "idle-tests.rs"]
mod tests;
