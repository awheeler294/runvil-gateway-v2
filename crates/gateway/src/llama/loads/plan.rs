//! Which models a load would unload (S-10.11, S-10.12): a pure decision
//! over a snapshot of the models that occupy room, so that the load makes
//! it ([`super::room`]) and `POST /admin/validate-model` can work out the
//! same steps without doing them (S-9.21).
//!
//! S-10.12's steps 3 to 6 (`allow_partial_fit` and the graphics card's
//! part) are not built: they need S-12's estimate (feature 13), so with
//! `fit` or `always` a load that keeps the others is done after S-10.11's
//! count.

use crate::llama::models::Slot;
use crate::settings::CoResidency;

/// What decides which models give way.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rules {
    /// `max_loaded_models`; 0 is no limit.
    pub(crate) limit: usize,
    /// `co_residency`.
    pub(crate) co: CoResidency,
    /// The load's `keep_loaded` (S-10.12; a request that loads counts as
    /// `true`, S-10.2).
    pub(crate) keep_loaded: bool,
}

/// Why no room can be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The limit is reached and no model can be unloaded (S-10.11).
    Busy {
        /// `max_loaded_models`.
        limit: usize,
    },
}

/// The next step of making room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Next {
    /// There is room.
    Done,
    /// This model is to be unloaded, then the step is taken again.
    Unload(String),
    /// More room is needed and no model can be unloaded.
    Stuck(Refusal),
}

/// The next step with `slots`, the other models that occupy room.
pub(crate) fn next(slots: &[Slot], rules: &Rules) -> Next {
    let least_recently_used = || {
        slots
            .iter()
            .filter(|slot| slot.candidate)
            .min_by_key(|slot| slot.last_used)
            .map(|slot| slot.name.clone())
    };
    // The limit first, in every mode (S-10.11).
    if rules.limit > 0 && slots.len() >= rules.limit {
        return least_recently_used().map_or(
            Next::Stuck(Refusal::Busy { limit: rules.limit }),
            Next::Unload,
        );
    }
    // Not asked to keep the others: every candidate goes (S-10.12 step 2).
    if rules.co != CoResidency::Off && !rules.keep_loaded {
        return least_recently_used().map_or(Next::Done, Next::Unload);
    }
    Next::Done
}

/// The models, in the order they would be unloaded, to make room with
/// `slots`; the refusal when that cannot be done, in which case nothing is
/// to be unloaded.
pub(crate) fn would_unload(mut slots: Vec<Slot>, rules: &Rules) -> Result<Vec<String>, Refusal> {
    let mut out = Vec::new();
    loop {
        match next(&slots, rules) {
            Next::Done => return Ok(out),
            Next::Stuck(refusal) => return Err(refusal),
            Next::Unload(name) => {
                slots.retain(|slot| slot.name != name);
                out.push(name);
            }
        }
    }
}

#[cfg(test)]
#[path = "plan-tests.rs"]
mod tests;
