//! S-19.41: the library's looks at the scan folders (S-19.17), each waited
//! for at most [`FOLDER_WAIT`] (the owner's 5 seconds, decision 531), so a
//! network folder that hangs or a sleeping drive never holds the library
//! up.
//!
//! Every folder's look starts at once, each on a thread of its own, and all
//! are waited for until the same moment, the limit after they started.
//! A look not done by then is given up: the folder keeps the models its
//! last finished look found (none before the first), so they stay listed
//! and loaded, and it reads `slow` in the scan folders' report
//! ([`super::scan_report`]) until a look of it ends. The look given up
//! keeps running; when it ends, what it found is the folder's last look.
//! At most one look of a folder runs at a time: while one still runs, the
//! next scan starts no other and waits for that one instead, so stuck looks
//! never pile up; once the folder reads `slow` it is not waited for again
//! until its look ends: its last models are given at once. A folder listed twice (written one way) is looked at once.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::scan::{Found, ScanDir, look};
use crate::library::known::normalised;

/// How long the library waits for one scan folder's look (decision 531).
pub(crate) const FOLDER_WAIT: Duration = Duration::from_secs(5);

/// What one look at a scan folder gives: the folder as the disk gives it
/// and its models, or nothing when it is not looked in.
pub(super) type Looked = Option<(PathBuf, Vec<Found>)>;

/// What looks at a scan folder: the folder, the models folder skipped and
/// the Gateway's own link folder never entered.
pub(super) type LookFn = Arc<dyn Fn(&ScanDir, &Path, &Path) -> Looked + Send + Sync>;

/// `mutex`'s value, also after a panic elsewhere.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One folder's looks.
#[derive(Default)]
struct Slot {
    /// Where its looks stand.
    state: Mutex<State>,
    /// Told each time a look of it ends.
    ended: Condvar,
}

/// Where one folder's looks stand.
#[derive(Default)]
struct State {
    /// What its last finished look found.
    last: Looked,
    /// Whether a look of it runs now.
    running: bool,
    /// How many of its looks have ended.
    ended: u64,
    /// Whether its last look was given up and none has ended since.
    slow: bool,
}

/// Ends a folder's look when dropped: what it found becomes the folder's
/// last look; a look that stopped without an answer (it panicked, or its
/// thread could not start) keeps the last one.
struct Ending {
    /// The folder's looks.
    slot: Arc<Slot>,
    /// What the look found, once it has.
    looked: Option<Looked>,
}

impl Drop for Ending {
    fn drop(&mut self) {
        let mut state = locked(&self.slot.state);
        if let Some(looked) = self.looked.take() {
            state.last = looked;
        }
        state.running = false;
        state.ended = state.ended.wrapping_add(1);
        state.slow = false;
        drop(state);
        self.slot.ended.notify_all();
    }
}

impl Slot {
    /// Starts a look of `dir` by `look` unless one runs already; gives how
    /// many looks had ended before, which tells a newer answer.
    fn start(
        self: &Arc<Self>,
        dir: &ScanDir,
        look: &LookFn,
        models_dir: &Path,
        links: &Path,
    ) -> u64 {
        let mut state = locked(&self.state);
        let before = state.ended;
        if state.running {
            return before;
        }
        state.running = true;
        drop(state);
        let ending = Ending {
            slot: Arc::clone(self),
            looked: None,
        };
        let (dir, look) = (dir.clone(), Arc::clone(look));
        let (models_dir, links) = (models_dir.to_path_buf(), links.to_path_buf());
        let started = std::thread::Builder::new()
            .name("scan-folder-look".to_owned())
            .spawn(move || {
                // The whole guard moves here, so it ends the look even if
                // the look panics.
                let mut ending = ending;
                ending.looked = Some(look(&dir, &models_dir, &links));
            });
        if let Err(error) = started {
            // The closure, and with it `ending`, is dropped: the look ends.
            tracing::warn!("a scan folder's look could not start: {error}");
        }
        before
    }

    /// What the folder's look gives by `deadline`: a look ended after
    /// `before` looks, else (given up, the folder now `slow`) the last one.
    /// A folder already `slow` whose look still runs answers at once with
    /// the last one, so a stuck folder never slows every listing.
    fn wait(&self, before: u64, deadline: Instant) -> Looked {
        let mut state = locked(&self.state);
        loop {
            if state.ended != before || state.slow {
                return state.last.clone();
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                state.slow = true;
                return state.last.clone();
            }
            state = self
                .ended
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// The scan folders' looks.
pub(crate) struct Looks {
    /// Each folder's looks, by the folder written one way.
    folders: Mutex<HashMap<String, Arc<Slot>>>,
    /// How long one folder's look is waited for.
    limit: Duration,
    /// What looks at a folder.
    look: LookFn,
}

impl fmt::Debug for Looks {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Looks")
            .field("limit", &self.limit)
            .finish_non_exhaustive()
    }
}

impl Default for Looks {
    fn default() -> Self {
        Self {
            folders: Mutex::new(HashMap::new()),
            limit: FOLDER_WAIT,
            look: Arc::new(look),
        }
    }
}

impl Looks {
    /// Looks waited for `limit` each, made by `look`, for the tests.
    #[cfg(test)]
    pub(super) fn new(limit: Duration, look: LookFn) -> Self {
        Self {
            folders: Mutex::new(HashMap::new()),
            limit,
            look,
        }
    }

    /// How long one folder's look is waited for.
    pub(crate) fn limit(&self) -> Duration {
        self.limit
    }

    /// Whether the last look of `folder` was given up, with none ended
    /// since.
    pub(crate) fn slow(&self, folder: &Path) -> bool {
        locked(&self.folders)
            .get(&normalised(folder))
            .is_some_and(|slot| locked(&slot.state).slow)
    }

    /// Every model in the scan folders `dirs`, in order, before S-19.3 and
    /// S-19.5, skipping the models folder `models_dir` and never entering
    /// the Gateway's own link folder `links`: each folder's look, or what
    /// its last look found when this one is given up. A folder the disk
    /// gives as one already looked at is listed once.
    pub(super) fn found(&self, dirs: &[ScanDir], models_dir: &Path, links: &Path) -> Vec<Found> {
        let mut first = HashSet::new();
        let started: Vec<(Arc<Slot>, u64)> = dirs
            .iter()
            .filter(|dir| first.insert(normalised(&dir.path)))
            .map(|dir| {
                let slot = self.slot(&dir.path);
                let before = slot.start(dir, &self.look, models_dir, links);
                (slot, before)
            })
            .collect();
        self.forget_others(&first);
        let deadline = Instant::now() + self.limit;
        let mut seen = HashSet::new();
        let mut all = Vec::new();
        let mut slow = 0usize;
        for (slot, before) in started {
            let looked = slot.wait(before, deadline);
            if locked(&slot.state).slow {
                slow += 1;
            }
            if let Some((real, models)) = looked
                && seen.insert(real)
            {
                all.extend(models);
            }
        }
        if slow > 0 {
            tracing::warn!(
                "{slow} scan folder(s) did not answer within {} seconds; listing what was found there before",
                self.limit.as_secs()
            );
        }
        all
    }

    /// `folder`'s looks, made now if new.
    fn slot(&self, folder: &Path) -> Arc<Slot> {
        Arc::clone(locked(&self.folders).entry(normalised(folder)).or_default())
    }

    /// Forgets the folders no longer in effect (`kept`, written one way),
    /// except one whose look still runs.
    fn forget_others(&self, kept: &HashSet<String>) {
        locked(&self.folders)
            .retain(|folder, slot| kept.contains(folder) || locked(&slot.state).running);
    }
}

impl crate::library::Library {
    /// The same library, its scan folders looked at by `looks`, for the
    /// tests.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_scan_looks(mut self, looks: Looks) -> Self {
        self.sources.looks = Arc::new(looks);
        self
    }
}

#[cfg(test)]
#[path = "scan_looks-tests.rs"]
mod tests;
