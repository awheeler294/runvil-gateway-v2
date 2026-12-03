//! Starting a model for the request that needs it, one whose model server
//! died (S-1.17) or, with `load_on_request`, one that is not ready
//! (S-10.2), and abandoning that load when the request goes away before it
//! ends (S-1.19).
//!
//! The load runs on a task of its own, so it always reaches its end however
//! far it had come when the request went away (while making room, say): an
//! abandoned load is cancelled as an unload cancels one (S-10.9) and ends
//! `unloaded` with 0 bytes loaded, releasing whoever waits on it. Only the
//! request whose call began the load abandons it; one that merely waited
//! on another caller's load never does (OVERNIGHT-DECISIONS.md 157).

use std::sync::{Arc, Mutex, PoisonError};

use super::{Loads, load_failed};
use crate::hf::Whose;
use crate::http::error::ApiError;
use crate::llama::models::{Models, State};

impl Loads {
    /// Loads `name` for a request (S-1.17, S-10.2), by the rules of any
    /// load (S-10.5), as asking to keep the other models (S-10.2): it
    /// joins a load of `name` already running (S-10.4) and starts a fresh
    /// one if that fails.
    pub(crate) async fn start_for_request(self: &Arc<Self>, name: &str) -> Result<(), ApiError> {
        let turn = Arc::new(Turn::default());
        let loads = Arc::clone(self);
        let (owned, noted) = (name.to_owned(), Arc::clone(&turn));
        let loading = tokio::spawn(async move {
            let models = loads.loader.models.clone();
            let began = || noted.began(&models, &owned);
            loads
                .load_noting(&owned, (false, Whose::Nobody), &began)
                .await
                .map(|_| ())
        });
        let mut request = Request {
            turn: &turn,
            models: &self.loader.models,
            name,
            here: true,
        };
        let ended = loading.await;
        request.here = false;
        ended.unwrap_or_else(|error| {
            Err(load_failed(format!(
                "model \"{name}\": its load ended ({error})"
            )))
        })
    }

    /// Whether loading `name` for a request would download files (S-18),
    /// so that a streamed request is not turned into an early stream
    /// (S-8.2): its model is downloading already, or its files are not on
    /// the computer. A model that cannot be found is not (its load answers).
    pub(crate) async fn would_download(&self, name: &str) -> bool {
        if self.loader.models.state(name).map(|(state, _)| state) == Some(State::Downloading) {
            return true;
        }
        self.find(Some(name))
            .await
            .is_ok_and(|target| target.needs_download())
    }
}

/// Whether the request's own call began the load, and whether the request
/// went away; once both, the load is abandoned, whichever came first.
#[derive(Debug, Default)]
struct Turn(Mutex<(bool, bool)>);

impl Turn {
    /// The request's call began the load of `name`.
    fn began(&self, models: &Models, name: &str) {
        let mut turn = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        turn.0 = true;
        if turn.1 {
            models.abandon(name);
        }
    }

    /// The request went away before the load of `name` ended.
    fn gone(&self, models: &Models, name: &str) {
        let mut turn = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        turn.1 = true;
        if turn.0 {
            models.abandon(name);
        }
    }
}

/// The request waiting for the load; dropped while `here`, it has gone.
struct Request<'a> {
    turn: &'a Turn,
    models: &'a Models,
    name: &'a str,
    here: bool,
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        if self.here {
            self.turn.gone(self.models, self.name);
        }
    }
}

#[cfg(test)]
#[path = "restart-tests.rs"]
mod tests;
