//! Staging, reviewing, reverting and applying a settings edit happen one
//! at a time (S-2.9): each runs its disk work on a blocking task while
//! holding [`Edits`]. A caller stops waiting after its time limit (decision
//! 13), but the work it started keeps the lock until it ends, so a later
//! call never sees it half done.
//!
//! A revert asked for while an apply waits or runs cancels the apply
//! before it writes anything (S-2.9; the cancel route itself is feature
//! 18's, OVERNIGHT-DECISIONS.md 358): the apply takes a [`Edits::ticket`]
//! when it is asked for and, just before writing, gives up when a cancel
//! came since ([`Edits::cancelled_since`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::sync::Mutex;

/// The one lock of the settings edits.
#[derive(Debug, Clone, Default)]
pub(crate) struct Edits {
    /// Held by the edit running.
    lock: Arc<Mutex<()>>,
    /// How many cancels were asked for so far.
    cancels: Arc<AtomicU64>,
}

/// Why an edit's work gave no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Late {
    /// It did not end within the time limit (waiting for the lock
    /// included).
    TimedOut,
    /// The blocking task stopped; why.
    Stopped(String),
}

impl Edits {
    /// Runs `work` on a blocking task once no other edit runs, giving its
    /// result, or [`Late`] when that takes more than `wait` or the task
    /// stops.
    pub(crate) async fn run<T, F>(&self, wait: Duration, work: F) -> Result<T, Late>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        let lock = Arc::clone(&self.lock);
        let ran = tokio::time::timeout(wait, async move {
            let guard = lock.lock_owned().await;
            tokio::task::spawn_blocking(move || {
                let _held = guard;
                work()
            })
            .await
        })
        .await;
        match ran {
            Ok(Ok(done)) => Ok(done),
            Ok(Err(error)) => Err(Late::Stopped(error.to_string())),
            Err(_) => Err(Late::TimedOut),
        }
    }

    /// The lock, when no edit holds it now: for reads that must never wait
    /// but may act only while no edit runs.
    pub(crate) fn try_hold(&self) -> Option<tokio::sync::OwnedMutexGuard<()>> {
        Arc::clone(&self.lock).try_lock_owned().ok()
    }

    /// A mark of the cancels so far, taken when an apply is asked for.
    pub(crate) fn ticket(&self) -> u64 {
        self.cancels.load(Ordering::SeqCst)
    }

    /// Cancels every apply asked for before now that has not begun writing.
    pub(crate) fn cancel_applies(&self) {
        self.cancels.fetch_add(1, Ordering::SeqCst);
    }

    /// Whether a cancel was asked for since `ticket` was taken.
    pub(crate) fn cancelled_since(&self, ticket: u64) -> bool {
        self.ticket() != ticket
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    use super::{Edits, Late};

    #[tokio::test]
    async fn s2_9_edits_run_one_at_a_time_and_a_late_one_keeps_the_lock() {
        let edits = Edits::default();
        let (release, held) = mpsc::channel::<()>();
        let inside = Arc::new(AtomicUsize::new(0));
        let first = {
            let inside = Arc::clone(&inside);
            edits.run(Duration::from_millis(200), move || {
                inside.fetch_add(1, Ordering::SeqCst);
                held.recv().ok();
                inside.fetch_sub(1, Ordering::SeqCst);
            })
        };
        // The first gives up waiting, but its work still holds the lock.
        assert_eq!(first.await, Err(Late::TimedOut));
        let second = {
            let inside = Arc::clone(&inside);
            edits.run(Duration::from_millis(200), move || {
                inside.load(Ordering::SeqCst)
            })
        };
        assert_eq!(second.await, Err(Late::TimedOut));
        release.send(()).unwrap();
        let third = {
            let inside = Arc::clone(&inside);
            edits.run(Duration::from_secs(10), move || {
                inside.load(Ordering::SeqCst)
            })
        };
        assert_eq!(third.await, Ok(0));
    }

    #[test]
    fn s2_9_a_cancel_counts_only_for_applies_asked_for_before_it() {
        let edits = Edits::default();
        let before = edits.ticket();
        assert!(!edits.cancelled_since(before));
        edits.clone().cancel_applies();
        assert!(edits.cancelled_since(before));
        assert!(!edits.cancelled_since(edits.ticket()));
    }
}
