//! What the monitor keeps (S-21.20): every running row and the newest 50
//! finished rows, finished rows ordered by when they finished; full
//! prompts up to 64 MiB for all rows together, newest first, an older
//! row's full prompt let go past that (its preview stays). Running rows
//! count as newest, newest started first (decision of 17.5). While their
//! replies are gathered, the running rows' recordings hold at most 64 MiB
//! together ([`Budget`]); past it a row stops gathering, marked cut, and
//! its reply passes on as ever (decision of the 17.5 review).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::row::Row;

/// A row, shared by the monitor and its request's recording.
pub(crate) type Shared = Arc<Mutex<Row>>;

/// `row`, locked.
pub(crate) fn lock(row: &Shared) -> MutexGuard<'_, Row> {
    row.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How much is kept.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// The most finished rows.
    pub(crate) finished: usize,
    /// The most bytes of full prompts, all rows together.
    pub(crate) prompts: usize,
    /// The most bytes the running rows' recordings hold together while
    /// gathering their replies (decision of the 17.5 review).
    pub(crate) gathering: usize,
}

impl Limits {
    /// The spec's: 50 finished rows, 64 MiB of prompts.
    pub(crate) const SPEC: Self = Self {
        finished: 50,
        prompts: 64 * 1024 * 1024,
        gathering: 64 * 1024 * 1024,
    };
}

/// The bytes the running rows' recordings hold while gathering, all
/// together, within [`Limits::gathering`].
#[derive(Debug, Default)]
pub(crate) struct Budget(AtomicUsize);

impl Budget {
    /// Takes `bytes` more when the total stays within `limit`.
    pub(crate) fn take(&self, bytes: usize, limit: usize) -> bool {
        self.0
            .try_update(Ordering::AcqRel, Ordering::Acquire, |used| {
                used.checked_add(bytes).filter(|total| *total <= limit)
            })
            .is_ok()
    }

    /// Gives `bytes` back.
    pub(crate) fn give(&self, bytes: usize) {
        let _ = self
            .0
            .try_update(Ordering::AcqRel, Ordering::Acquire, |used| {
                Some(used.saturating_sub(bytes))
            });
    }

    /// The bytes held now.
    #[cfg(test)]
    pub(crate) fn used(&self) -> usize {
        self.0.load(Ordering::Acquire)
    }
}

/// The rows.
#[derive(Debug, Default)]
pub(crate) struct Rows {
    /// The running rows, oldest started first.
    pub(crate) running: Vec<Shared>,
    /// The finished rows, newest finished first.
    pub(crate) finished: VecDeque<Shared>,
}

impl Rows {
    /// Every row, newest first: running rows newest started first, then
    /// finished rows newest finished first.
    pub(crate) fn newest_first(&self) -> impl Iterator<Item = &Shared> {
        self.running.iter().rev().chain(self.finished.iter())
    }

    /// Drops the finished rows past `limits`, and lets go of the full
    /// prompts past its budget.
    pub(crate) fn trim(&mut self, limits: Limits) {
        self.finished.truncate(limits.finished);
        let mut used = 0usize;
        for row in self.newest_first() {
            let mut row = lock(row);
            let Some(size) = row.prompt.as_ref().map(|prompt| prompt.len()) else {
                continue;
            };
            if used + size <= limits.prompts {
                used += size;
            } else {
                row.prompt = None;
            }
        }
    }
}

#[cfg(test)]
#[path = "keep-tests.rs"]
mod tests;
