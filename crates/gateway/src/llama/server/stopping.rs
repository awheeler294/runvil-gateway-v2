//! Whether a model server's stop has begun and ended (S-1.20, S-1.24): a
//! split of [`super`] (its file would pass 500 lines).
//!
//! Stopping one twice is harmless (S-1.20), but the second caller must not
//! return before the first caller's stop has ended: the stop sequence
//! (S-1.24) returns only once every model server's stop has ended, so the
//! Gateway never exits while one is still being ended, its record entry
//! (S-1.14) and processor-only copy (S-13.38) not yet removed.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

#[cfg(test)]
use std::sync::Arc;

/// A model server's stop: begun once, ended once.
#[derive(Debug, Default)]
pub(crate) struct Stopping {
    /// Whether a stop has begun, and whether it has ended.
    state: Mutex<(bool, bool)>,
    /// Told when the stop ends.
    ended: Condvar,
    /// For tests: holds the first stop once it has begun.
    #[cfg(test)]
    gate: Option<Arc<Gate>>,
}

impl Stopping {
    /// For tests: a stop whose first caller waits at `gate`.
    #[cfg(test)]
    pub(crate) fn gated(gate: Arc<Gate>) -> Self {
        Self {
            gate: Some(gate),
            ..Self::default()
        }
    }

    /// Whether a stop has begun.
    pub(crate) fn begun(&self) -> bool {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).0
    }

    /// Begins the stop: `true` for the first caller, who then ends it with
    /// [`Stopping::end`]. A later caller waits up to `limit` for the stop
    /// under way to end, and gets `false`.
    pub(crate) fn begin(&self, limit: Duration) -> bool {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.0 {
            state.0 = true;
            drop(state);
            #[cfg(test)]
            if let Some(gate) = &self.gate {
                gate.pass();
            }
            return true;
        }
        let deadline = Instant::now() + limit;
        while !state.1 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                tracing::warn!("a model server's stop did not end within {limit:?}");
                break;
            }
            state = self
                .ended
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        false
    }

    /// Ends the stop, letting any caller waiting in [`Stopping::begin`] go.
    pub(crate) fn end(&self) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).1 = true;
        self.ended.notify_all();
    }
}

/// For tests: a gate the first stop (or a held start,
/// `Models::hold_starts`) waits at until released.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct Gate {
    /// Whether the stop reached the gate, and whether it was released.
    state: Mutex<(bool, bool)>,
    /// Told when either changes.
    changed: Condvar,
}

#[cfg(test)]
impl Gate {
    /// Called by the one held: says it is here and waits for release.
    pub(crate) fn pass(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.0 = true;
        self.changed.notify_all();
        while !state.1 {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Waits until the first stop is at the gate.
    pub(crate) fn wait_reached(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        while !state.0 {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Lets the first stop go on.
    pub(crate) fn release(&self) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).1 = true;
        self.changed.notify_all();
    }
}
