//! Each release-notes read, kept (S-13.28): a read of the releases between
//! the installed release and the newest one is kept 24 hours after a
//! success; after a failure it is not asked again for 60 seconds, the copy
//! under 24 hours old (if any) being used meanwhile; `force_refresh` asks
//! again at most once every 30 seconds per release, and never during a
//! rate-limit hold (S-13.9). Both waits hold for a forced read too
//! (proposed decision, 9f route). One read runs at a time; a read that
//! ended while another waited is that one's answer as well. Waiting for
//! another read ends at the request's deadline (the overall 30 seconds);
//! the answer is then as when GitHub cannot be reached (9f review).
//!
//! A read that did not reach the installed release is kept like a failure
//! (not asked again for 60 seconds), and what it read is the answer
//! meanwhile, unless a whole read under 24 hours old is kept.
//!
//! A read is one pair of installed and newest release: the installed
//! release is the record's, so in practice it is one per newest release.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::Listing;
use crate::llama::manage::hold::Hold;

/// How long a success is kept.
pub(crate) const KEEP_SUCCESS: Duration = Duration::from_hours(24);

/// How long GitHub is not asked again after a failure.
pub(crate) const KEEP_FAILURE: Duration = Duration::from_secs(60);

/// How often `force_refresh` may ask again.
pub(crate) const FORCE_EVERY: Duration = Duration::from_secs(30);

/// How long ago a read's last success, last failure and last asking were.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Ages {
    /// Since the last success.
    pub(crate) success: Option<Duration>,
    /// Since the last failure (since the last success, if any).
    pub(crate) failure: Option<Duration>,
    /// Since GitHub was last asked.
    pub(crate) asked: Option<Duration>,
}

/// What to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Use the kept answer, if any.
    Kept,
    /// Ask GitHub.
    Ask,
}

/// What to do with a read of `ages`, `force`d or not, `held` or not.
pub(crate) fn step(ages: Ages, force: bool, held: bool) -> Step {
    let within = |age: Option<Duration>, limit: Duration| age.is_some_and(|age| age < limit);
    if held || within(ages.failure, KEEP_FAILURE) {
        return Step::Kept;
    }
    let use_kept = if force {
        within(ages.asked, FORCE_EVERY)
    } else {
        within(ages.success, KEEP_SUCCESS)
    };
    if use_kept { Step::Kept } else { Step::Ask }
}

impl Entry {
    /// The answer kept at `now`: the success kept under 24 hours, else
    /// what the last read read when it failed less than 60 seconds ago.
    fn answer(&self, now: Instant) -> Option<Listing> {
        let fresh = self
            .success
            .as_ref()
            .filter(|(at, _)| now.saturating_duration_since(*at) < KEEP_SUCCESS)
            .map(|(_, listing)| listing.clone());
        let recent = self
            .failed
            .is_some_and(|at| now.saturating_duration_since(at) < KEEP_FAILURE);
        fresh.or_else(|| self.partial.clone().filter(|_| recent))
    }

    /// How long ago its answers came, at `now`.
    fn ages(&self, now: Instant) -> Ages {
        let age = |at: Option<Instant>| at.map(|at| now.saturating_duration_since(at));
        Ages {
            success: age(self.success.as_ref().map(|(at, _)| *at)),
            failure: age(self.failed),
            asked: age(self.asked),
        }
    }

    /// Whether it still matters at `now`: a success under 24 hours, or an
    /// asking or failure recent enough to hold back the next one.
    fn in_use(&self, now: Instant) -> bool {
        let ages = self.ages(now);
        let within = |age: Option<Duration>, limit: Duration| age.is_some_and(|age| age < limit);
        within(ages.success, KEEP_SUCCESS)
            || within(ages.failure, KEEP_FAILURE)
            || within(ages.asked, FORCE_EVERY)
    }
}

/// What [`Kept::get`] does with a read.
enum Decision {
    /// Answers with this (the kept answer, or nothing).
    Use(Option<Listing>),
    /// Asks GitHub.
    Ask,
}

/// One read's kept answers.
#[derive(Debug, Default)]
struct Entry {
    /// The last success and when it came.
    success: Option<(Instant, Listing)>,
    /// When the last failure came, if after the last success.
    failed: Option<Instant>,
    /// What the last failed read read before it stopped, if anything.
    partial: Option<Listing>,
    /// When GitHub was last asked.
    asked: Option<Instant>,
}

/// The reads, by installed and newest release.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    entries: Mutex<HashMap<(String, String), Entry>>,
    /// Held while GitHub is asked: one read at a time.
    asking: tokio::sync::Mutex<()>,
}

impl Kept {
    /// The changes between `installed` and `latest`: kept, or read with
    /// `read`; `None` when they cannot be read.
    pub(crate) async fn get<F>(
        &self,
        installed: &str,
        latest: &str,
        force: bool,
        hold: &Hold,
        deadline: tokio::time::Instant,
        read: impl FnOnce() -> F,
    ) -> Option<Listing>
    where
        F: Future<Output = Result<Listing, String>>,
    {
        let key = (installed.to_owned(), latest.to_owned());
        let arrived = Instant::now();
        if let Decision::Use(kept) = self.decide(&key, force, hold, None) {
            return kept;
        }
        let Ok(_asking) = tokio::time::timeout_at(deadline, self.asking.lock()).await else {
            return self.kept_answer(&key);
        };
        if let Decision::Use(kept) = self.decide(&key, force, hold, Some(arrived)) {
            return kept;
        }
        let answer = read().await;
        if let Err(reason) = &answer {
            tracing::warn!("the llama.cpp release notes cannot be read: {reason}");
        }
        self.store(installed, latest, answer)
    }

    /// The answer kept for `key` now, if any.
    fn kept_answer(&self, key: &(String, String)) -> Option<Listing> {
        let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries
            .get(key)
            .and_then(|entry| entry.answer(Instant::now()))
    }

    /// Whether to use the kept answer for `key` or ask GitHub. With
    /// `arrived`, a read asked since then is used as it is.
    fn decide(
        &self,
        key: &(String, String),
        force: bool,
        hold: &Hold,
        arrived: Option<Instant>,
    ) -> Decision {
        let now = Instant::now();
        let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(entry) = entries.get(key) else {
            return if hold.remaining().is_some() {
                Decision::Use(None)
            } else {
                Decision::Ask
            };
        };
        let asked_meanwhile = arrived
            .zip(entry.asked)
            .is_some_and(|(arrived, asked)| asked >= arrived);
        if asked_meanwhile {
            return Decision::Use(entry.answer(now));
        }
        match step(entry.ages(now), force, hold.remaining().is_some()) {
            Step::Kept => Decision::Use(entry.answer(now)),
            Step::Ask => Decision::Ask,
        }
    }

    /// Keeps `answer` for the read of `installed` and `latest`, asked now;
    /// the changes to answer with: on a failure, the success kept under 24
    /// hours, else what the read read before it stopped, if anything. Reads
    /// no longer in use are dropped.
    pub(crate) fn store(
        &self,
        installed: &str,
        latest: &str,
        answer: Result<Listing, String>,
    ) -> Option<Listing> {
        let now = Instant::now();
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries.retain(|_, entry| entry.in_use(now));
        let entry = entries
            .entry((installed.to_owned(), latest.to_owned()))
            .or_default();
        entry.asked = Some(now);
        match answer {
            Ok(listing) if listing.complete => {
                entry.success = Some((now, listing.clone()));
                entry.failed = None;
                entry.partial = None;
                Some(listing)
            }
            read => {
                entry.failed = Some(now);
                entry.partial = read.ok();
                entry.answer(now)
            }
        }
    }
}

#[cfg(test)]
#[path = "kept-tests.rs"]
mod tests;
