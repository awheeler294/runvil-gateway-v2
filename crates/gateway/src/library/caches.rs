//! Cache sizes, `GET /admin/caches` (S-19.36), and one Hugging Face cache
//! in detail, `GET /admin/caches/{key}` (S-19.37): the rows of S-19.33 and
//! S-19.34 ([`rows`], pip's and npm's answers from [`ask`], S-19.48), each
//! folder judged first ([`plan`]) and walked read only ([`measure`],
//! S-19.35); the answers are made in [`answer`], the routes in [`routes`].
//!
//! Sizes are kept a minute per row and set of places, then measured again
//! when asked; `refresh` measures every row again. A row whose last
//! measuring took over 2 seconds is answered with its last size and
//! measured again in the background, with `refreshing` true (S-19.49). One
//! measuring runs per row at a time ([`Shared`]); a request waits at most
//! the library's wait, and a row not measured by then is answered with its
//! last size (0 before its first) and `refreshing` true while its
//! measuring goes on. A walk stops after [`WALK_LIMIT`]. Nothing is
//! created, written or deleted anywhere.

mod answer;
pub(crate) mod ask;
mod clear;
mod empty;
mod hf;
mod keep;
mod measure;
mod plan;
mod routes;
pub(crate) mod rows;

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::Library;
use super::browse::drives::{Place, drive_letter, place_of};
use super::browse::finished;
use super::shared::{Outcome, Shared};
pub(crate) use answer::{CacheRow, Cleared, Entry, Sizes};
use measure::Judge;
use plan::Planned;
use rows::{Env, Os};

/// How long sizes are kept (S-19.35).
pub(crate) const KEEP: Duration = Duration::from_secs(60);

/// A row whose last measuring took longer is measured in the background
/// (S-19.49).
pub(crate) const SLOW: Duration = Duration::from_secs(2);

/// The longest one row's walk goes on; past it, what was counted so far is
/// its size, and a warning is logged.
pub(crate) const WALK_LIMIT: Duration = Duration::from_secs(120);

/// How long before the request's end a breakdown's walk stops, so what was
/// counted is answered in time (S-19.37).
pub(crate) const ENTRIES_MARGIN: Duration = Duration::from_secs(1);

/// The most earlier Hugging Face cache locations read (S-2.17).
const EARLIER: usize = 16;

/// What reads the environment's variables.
pub(crate) type Variables = Arc<dyn Fn(&str) -> Option<OsString> + Send + Sync>;

/// What the rows are worked out from, set at start-up.
#[derive(Clone)]
pub(crate) struct Setup {
    /// The home folder.
    pub(crate) home: PathBuf,
    /// The computer's temporary folder.
    pub(crate) temp: PathBuf,
    /// The Hugging Face cache in use (S-2.17).
    pub(crate) hf_cache: PathBuf,
    /// Whether `[hf] cache_dir` places it.
    pub(crate) hf_setting: bool,
    /// The program's own folders.
    pub(crate) own: rows::Own,
    /// The environment's variables.
    pub(crate) var: Variables,
    /// What asks pip and npm (S-19.48).
    pub(crate) ask: ask::Ask,
    /// The system the usual folders are worked out for.
    pub(crate) os: Os,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            home: PathBuf::new(),
            temp: PathBuf::new(),
            hf_cache: PathBuf::new(),
            hf_setting: false,
            own: rows::Own::default(),
            var: Arc::new(|_| None),
            ask: ask::nobody(),
            os: Os::current(),
        }
    }
}

impl fmt::Debug for Setup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Setup")
            .field("home", &self.home)
            .field("hf_cache", &self.hf_cache)
            .finish_non_exhaustive()
    }
}

/// One row's sizes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Measured {
    /// Its size.
    size: u64,
    /// Its entries.
    entries: u64,
    /// The bytes on the system's drive.
    system_disk: u64,
    /// What a clear would free now (S-19.34), for the program's own caches.
    clear_size: u64,
    /// The entries a clear would remove now, for the program's own caches.
    clear_entries: u64,
}

/// A row's last measuring.
#[derive(Debug, Clone)]
struct Kept {
    /// The folders measured.
    roots: Vec<PathBuf>,
    /// When it ended.
    at: Instant,
    /// How long it took.
    took: Duration,
    /// What it found.
    measured: Measured,
}

/// The last measurings, by row.
type KeptRows = Arc<Mutex<HashMap<&'static str, Kept>>>;

/// The cache sizes' state.
#[derive(Debug)]
pub(crate) struct Caches {
    setup: Setup,
    kept: KeptRows,
    jobs: Shared<&'static str, Measured>,
    /// The breakdowns under way, one per row (S-19.37).
    breakdowns: Shared<&'static str, (Vec<Entry>, bool)>,
    asked: Mutex<Option<(Instant, ask::Asked)>>,
    /// Held while pip and npm are asked, so only one ask runs at a time.
    asking: Mutex<()>,
    keep: Duration,
    slow: Duration,
}

impl Default for Caches {
    fn default() -> Self {
        Self::new(Setup::default())
    }
}

/// `mutex`'s value, also after a panic elsewhere.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Caches {
    /// No sizes known yet, for `setup`.
    pub(crate) fn new(setup: Setup) -> Self {
        Self {
            setup,
            kept: Arc::new(Mutex::new(HashMap::new())),
            jobs: Shared::new(),
            breakdowns: Shared::new(),
            asked: Mutex::new(None),
            asking: Mutex::new(()),
            keep: KEEP,
            slow: SLOW,
        }
    }

    /// pip's and npm's answers (S-19.48): asked when `ask` and the last
    /// answers are older than a minute or `refresh`, one ask at a time; a
    /// request finding an ask under way waits for it and shares its
    /// answers. Without `ask`, the last answers, if any.
    fn asked(&self, ask: bool, refresh: bool) -> ask::Asked {
        let wanted = Instant::now();
        let usable = |last: Option<(Instant, ask::Asked)>| match last {
            Some((_, asked)) if !ask => Some(asked),
            Some((at, asked)) if at >= wanted || (!refresh && at.elapsed() < self.keep) => {
                Some(asked)
            }
            _ if !ask => Some(ask::Asked::default()),
            _ => None,
        };
        if let Some(asked) = usable(locked(&self.asked).clone()) {
            return asked;
        }
        let _one_at_a_time = locked(&self.asking);
        if let Some(asked) = usable(locked(&self.asked).clone()) {
            return asked;
        }
        let asked = ask::both(&self.setup.ask);
        *locked(&self.asked) = Some((Instant::now(), asked.clone()));
        asked
    }

    /// The Gateway's own folder of links to Ollama's files, which walks
    /// never enter (R-56).
    fn links(&self) -> PathBuf {
        crate::llama::links::folder(&self.setup.own.runtime)
    }
}

/// The measuring of `roots` for the row `key`, kept in `kept` when done;
/// for the program's own caches, `clearing` also counts what a clear would
/// remove now (S-19.34).
fn measuring(
    kept: KeptRows,
    key: &'static str,
    roots: Vec<PathBuf>,
    patterns: bool,
    (links, system): (PathBuf, Option<char>),
    clearing: Option<(Arc<Library>, Planned)>,
) -> impl FnOnce() -> Measured + Send + 'static {
    move || {
        let started = Instant::now();
        let deadline = started + WALK_LIMIT;
        let mut measured = Measured::default();
        for root in &roots {
            let walked = measure::walk(root, patterns, &links, deadline);
            if !walked.whole {
                tracing::warn!(
                    "measuring the cache {key} stopped after {} s; its size counts what was seen",
                    WALK_LIMIT.as_secs()
                );
            }
            measured.size = measured.size.saturating_add(walked.size);
            measured.entries = measured.entries.saturating_add(walked.entries);
            if system.is_some() && drive_letter(root) == system {
                measured.system_disk = measured.system_disk.saturating_add(walked.size);
            }
        }
        if let Some((library, plan)) = clearing {
            (measured.clear_size, measured.clear_entries) = library.clear_sizes(&plan);
        }
        locked(&kept).insert(
            key,
            Kept {
                roots,
                at: Instant::now(),
                took: started.elapsed(),
                measured,
            },
        );
        measured
    }
}

impl Library {
    /// The same library, listing the caches of `setup` (S-19.33).
    #[must_use]
    pub(crate) fn with_caches(mut self, setup: Setup) -> Self {
        self.caches = Caches::new(setup);
        self
    }

    /// The same library, keeping sizes `keep` and measuring in the
    /// background a row that took over `slow`.
    #[cfg(test)]
    pub(crate) fn with_cache_timing(mut self, keep: Duration, slow: Duration) -> Self {
        self.caches.keep = keep;
        self.caches.slow = slow;
        self
    }

    /// Whether a row is being measured, for unit tests.
    #[cfg(test)]
    pub(crate) fn measuring(&self, key: &'static str) -> bool {
        self.caches.jobs.running(&key)
    }

    /// The rows, each folder judged, and the home drive's size and free
    /// space; pip and npm asked when `ask` and their answers are older than
    /// a minute or `refresh`.
    fn plan(&self, ask: bool, refresh: bool) -> (Vec<Planned>, Option<(u64, u64)>) {
        let setup = &self.caches.setup;
        let drives = Arc::clone(&self.folders.drives);
        let local = move |place: &Path| place_of(drives.as_ref(), place) == Place::Local;
        let links = self.caches.links();
        let judge = Judge {
            local: &local,
            links: &links,
        };
        let asked = self.caches.asked(ask, refresh);
        let earlier = plan::earlier(&setup.own.state.join("hf-cache-history.toml"), &judge);
        let var = |name: &str| (setup.var)(name);
        let is_folder = |path: &Path| judge.is_folder(path);
        let env = Env {
            var: &var,
            home: &setup.home,
            temp: &setup.temp,
            os: setup.os,
            hf_cache: &setup.hf_cache,
            hf_setting: setup.hf_setting,
            earlier: &earlier,
            own: &setup.own,
            asked: &asked,
            is_folder: &is_folder,
        };
        let rows = rows::rows(&env);
        let guard = plan::guard(&env, &rows, &judge);
        let planned = rows
            .into_iter()
            .map(|row| plan::planned(row, &guard, &judge))
            .collect();
        let space = [&setup.own.state, &setup.home]
            .into_iter()
            .find(|folder| judge.is_folder(folder))
            .and_then(|folder| crate::system::drive_space(folder));
        (planned, space)
    }

    /// The cache sizes (S-19.36), every row measured again when `refresh`;
    /// or why the disk work failed.
    pub(crate) async fn cache_sizes(self: Arc<Self>, refresh: bool) -> Result<Sizes, String> {
        let deadline = Instant::now() + self.wait;
        let library = Arc::clone(&self);
        let work = tokio::task::spawn_blocking(move || library.plan(true, refresh));
        let (planned, space) = finished(work, deadline).await?;
        let system = (self.caches.setup.var)("SystemDrive")
            .and_then(|drive| drive_letter(Path::new(&format!("{}\\", drive.to_string_lossy()))));
        let links = self.caches.links();
        let mut answers: Vec<Option<(Measured, bool)>> = vec![None; planned.len()];
        let mut waits = Vec::new();
        for (at, plan) in planned.iter().enumerate() {
            let key = plan.row.key;
            let last = locked(&self.caches.kept).get(key).cloned();
            let work = measuring(
                Arc::clone(&self.caches.kept),
                key,
                plan.roots.clone(),
                plan.row.patterns,
                (links.clone(), system),
                (plan.row.owner == rows::Owner::OwnCache)
                    .then(|| (Arc::clone(&self), plan.clone())),
            );
            match last {
                Some(last)
                    if !refresh
                        && last.roots == plan.roots
                        && last.at.elapsed() < self.caches.keep =>
                {
                    answers[at] = Some((last.measured, false));
                }
                Some(last) if last.took > self.caches.slow => {
                    let _ = self.caches.jobs.run(key, Duration::ZERO, work).await;
                    answers[at] = Some((last.measured, true));
                }
                last => {
                    let jobs = &self.caches.jobs;
                    let fallback = last.map_or_else(Measured::default, |last| last.measured);
                    waits.push(async move {
                        let outcome = jobs.run(key, super::left(deadline), work).await;
                        (at, outcome, fallback)
                    });
                }
            }
        }
        for (at, outcome, fallback) in futures_util::future::join_all(waits).await {
            answers[at] = Some(match outcome {
                Outcome::Done(measured) => (measured, false),
                Outcome::TimedOut => (fallback, true),
                Outcome::Failed(reason) => {
                    tracing::warn!("measuring a cache failed: {reason}");
                    (fallback, false)
                }
            });
        }
        let mut refreshing = false;
        let caches: Vec<CacheRow> = planned
            .iter()
            .zip(answers)
            .map(|(plan, answer)| {
                let (measured, busy) = answer.unwrap_or_default();
                refreshing |= busy;
                answer::answered(plan, measured)
            })
            .collect();
        Ok(answer::sizes(caches, space, refreshing))
    }

    /// What is directly in the measured folders of the Hugging Face row
    /// `key` (S-19.37), largest first, then by path; `None` for another
    /// key; or why the disk work failed or ran out of time.
    pub(crate) async fn cache_entries(
        self: Arc<Self>,
        key: String,
    ) -> Result<Option<(Vec<Entry>, bool)>, String> {
        let Some(key) = rows::HF_KEYS.into_iter().find(|known| *known == key) else {
            return Ok(None);
        };
        let deadline = Instant::now() + self.wait;
        // The walk stops a little before the request's end, so what was
        // counted is answered, marked `truncated`.
        let walk_until = deadline
            .checked_sub(ENTRIES_MARGIN)
            .unwrap_or_else(Instant::now);
        let library = Arc::clone(&self);
        let work = move || library.breakdown(key, walk_until);
        match self
            .caches
            .breakdowns
            .run(key, super::left(deadline), work)
            .await
        {
            Outcome::Done(found) => Ok(Some(found)),
            Outcome::Failed(reason) => Err(reason),
            Outcome::TimedOut => Err("the disk did not answer in time".to_owned()),
        }
    }

    /// The breakdown of the Hugging Face row `key`, measured by
    /// `deadline`, and whether it ran out of time.
    fn breakdown(&self, key: &str, deadline: Instant) -> (Vec<Entry>, bool) {
        let (planned, _) = self.plan(false, false);
        let links = self.caches.links();
        let mut truncated = false;
        let mut entries: Vec<(String, PathBuf, u64)> = Vec::new();
        // A Hugging Face row's measured paths and roots go together; each
        // entry is shown under the measured path as written.
        for plan in planned.iter().filter(|plan| plan.row.key == key) {
            for (shown, root) in plan.measured_paths.iter().zip(&plan.roots) {
                let (found, whole) = measure::entries(root, &links, deadline);
                truncated |= !whole;
                entries.extend(
                    found
                        .into_iter()
                        .map(|(name, _, size)| (name.clone(), shown.join(&name), size)),
                );
                if truncated {
                    break;
                }
            }
        }
        entries.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
        let entries = entries
            .into_iter()
            .map(|(name, path, size)| answer::entry(name, &path, size))
            .collect();
        (entries, truncated)
    }
}

#[cfg(test)]
#[path = "caches-tests.rs"]
mod tests;
