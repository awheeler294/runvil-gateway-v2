//! The stop sequence's side of the models (S-1.20, S-1.24): a split of
//! [`super`] (its file would pass 500 lines).
//!
//! A model server is in its model's entry from just after it starts
//! ([`Models::started`]), so the stop sequence reaches it, ready or not.
//! Between starting the process and that moment its load holds a
//! [`StartUnderWay`]: the stop sequence waits for every one to end (up to
//! [`START_WAIT`]) before it looks for the model servers to stop, and once
//! the stop has begun no new start is allowed. So the stop sequence never
//! misses a model server that has just started, and the Gateway never exits
//! with one not yet stopped (KNOWN-PROBLEMS.md, 2026-11-26).

use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::Models;
use crate::llama::server::Server;
#[cfg(test)]
use crate::llama::server::stopping::Gate;

/// How long the stop sequence waits for the starts under way to reach
/// their models: only starting a process, recording it (S-1.14) and
/// opening its log file (S-1.12) remain.
const START_WAIT: Duration = Duration::from_secs(5);

/// The model server starts under way.
#[derive(Debug, Default)]
pub(super) struct Starts {
    /// How many; changed, and the stop begun, under this lock.
    count: Mutex<usize>,
    /// Told when one ends.
    ended: Condvar,
    /// For tests: holds a start once its process is running.
    #[cfg(test)]
    hold: Mutex<Option<Arc<Gate>>>,
}

/// A model server start under way: from just before its process starts
/// until its model knows of it ([`Models::started`]). Ends when dropped.
#[derive(Debug)]
pub(crate) struct StartUnderWay(Models);

impl Drop for StartUnderWay {
    fn drop(&mut self) {
        let starts = &(self.0).0.starts;
        let mut count = starts.count.lock().unwrap_or_else(PoisonError::into_inner);
        *count = count.saturating_sub(1);
        drop(count);
        starts.ended.notify_all();
    }
}

impl Models {
    /// Whether the stop sequence has begun.
    pub(crate) fn is_stopping(&self) -> bool {
        self.0.stopping.load(Ordering::Relaxed)
    }

    /// A model server is about to start; `None` once the stop sequence has
    /// begun: then none may.
    pub(crate) fn start_under_way(&self) -> Option<StartUnderWay> {
        let mut count = self
            .0
            .starts
            .count
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.is_stopping() {
            return None;
        }
        *count += 1;
        Some(StartUnderWay(self.clone()))
    }

    /// The stop sequence (S-1.24): no more loads, and every model server
    /// stopped, ones still loading included (S-1.20), ones just started
    /// too: the starts under way are waited for first.
    pub(crate) fn stop_all(&self) {
        self.no_more_starts();
        let servers: Vec<Arc<Server>> = {
            let entries = self
                .0
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            entries
                .iter()
                .filter_map(|entry| entry.server.clone())
                .collect()
        };
        for server in servers {
            server.stop();
        }
    }

    /// Begins the stop and waits (up to [`START_WAIT`]) for the starts
    /// under way to end.
    fn no_more_starts(&self) {
        let starts = &self.0.starts;
        let mut count = starts.count.lock().unwrap_or_else(PoisonError::into_inner);
        self.0.stopping.store(true, Ordering::Relaxed);
        let deadline = Instant::now() + START_WAIT;
        while *count > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                tracing::warn!(
                    "a model server start did not finish within {} seconds of the stop",
                    START_WAIT.as_secs()
                );
                break;
            }
            count = starts
                .ended
                .wait_timeout(count, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// For tests: every start from now on waits at `gate` once its process
    /// is running and recorded, before its model knows of it.
    #[cfg(test)]
    pub(crate) fn hold_starts(&self, gate: Arc<Gate>) {
        *self
            .0
            .starts
            .hold
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(gate);
    }

    /// For tests: a start whose process is running waits here when
    /// [`Models::hold_starts`] asked for it.
    #[cfg(test)]
    pub(crate) fn held_start(&self) {
        let gate = self
            .0
            .starts
            .hold
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(gate) = gate {
            gate.pass();
        }
    }
}
