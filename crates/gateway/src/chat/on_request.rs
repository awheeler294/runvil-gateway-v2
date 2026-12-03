//! Loading the model a request names (S-10.2, S-10.3), before the request
//! is served: with `[local] load_on_request` on, a model that is not
//! `ready` is loaded (or its running load joined) and the request waits;
//! a model whose model server died is started again either way (S-1.17).
//! What this leaves alone is refused by [`super::ready`] (S-10.3).

use tokio::time::Instant;

use super::limits::Clock;
use crate::http::Gate;
use crate::http::error::ApiError;
use crate::llama::models::{Found, State};

/// Whether the request must first start `name`, which is `found` (`None`
/// when the states have not met it) in the library: its model server
/// `died` (S-1.17), or `load_on_request` is on and it is not ready. The
/// start-up profile's load, and its turn still to come, are never joined or
/// started by a request (S-10.3); with the setting off a load is never
/// waited for either (S-10.3).
fn needs_load(found: Option<&Found>, died: bool, load_on_request: bool) -> bool {
    if died {
        return true;
    }
    if !load_on_request {
        return false;
    }
    let Some(found) = found else {
        return true;
    };
    match found.state {
        State::Ready => false,
        State::Loading | State::Downloading => !found.started_up,
        State::Unloaded => !found.waiting,
        State::Failed => true,
    }
}

/// Before a model is used: a model server found exited is noticed, and a
/// model the request needs started is loaded, by the same rules as any load
/// (S-1.17, S-10.2); a failed load is a failed request (S-10.28). The wait
/// is within the first-word limit counted from `started` (S-8.5): when it
/// runs out the answer is the 504, and the wait is dropped, so a load only
/// this request waited for is abandoned (S-1.19).
pub(super) async fn start_if_needed(
    gate: &Gate,
    name: &str,
    started: Instant,
) -> Result<(), ApiError> {
    crate::llama::load::notice_if_exited(&gate.models, name);
    let died = gate.models.has_died(name);
    let on = gate.loads.loading().load_on_request;
    if needs_load(gate.models.find(name).as_ref(), died, on) {
        let clock = Clock::start(gate.chat.limits(), started);
        let loading = gate.loads.start_for_request(name);
        match clock.first_by() {
            Some(by) => tokio::time::timeout_at(by, loading)
                .await
                .unwrap_or_else(|_| Err(clock.late_headers()))?,
            None => loading.await?,
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "on_request-tests.rs"]
mod tests;
