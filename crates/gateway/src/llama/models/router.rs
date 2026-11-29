//! The local models as llama-server's router lists them, `GET /models`
//! (S-4.13), and as `/health` names them (S-4.15): by their public names
//! (S-9.9), with their states (S-10.1). Nothing is read from disk.

use schemars::JsonSchema;
use serde::Serialize;

use super::{Models, State};
use crate::library::hide::public_name;
use crate::library::names::{Forms, Matcher, Reached};

/// `GET /models`'s answer (S-4.13).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "RouterModelList")]
pub(crate) struct RouterList {
    /// Always `list`.
    object: &'static str,
    /// Every local model the Gateway knows, loaded or not.
    data: Vec<RouterModel>,
}

/// One local model of `GET /models` (S-4.13).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "RouterModel")]
pub(crate) struct RouterModel {
    /// The model's public name.
    id: String,
    /// Always `model`.
    object: &'static str,
    /// Its state.
    status: RouterStatus,
}

/// A model's state as llama-server's router gives it (S-4.13).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "RouterModelStatus")]
pub(crate) struct RouterStatus {
    /// `loaded` (ready), `loading` (loading or downloading), `failed` or
    /// `unloaded`.
    value: &'static str,
}

/// The router's word for `state` (S-4.13); a model with no state yet is
/// `unloaded`.
fn router_value(state: Option<State>) -> &'static str {
    match state {
        Some(State::Ready) => "loaded",
        Some(State::Loading | State::Downloading) => "loading",
        Some(State::Failed) => "failed",
        Some(State::Unloaded) | None => "unloaded",
    }
}

impl Models {
    /// `GET /models`'s answer (S-4.13): every local model a request could
    /// name, in the library's order `order` then the others the states
    /// know, each by its public name with its state. Each name is listed
    /// once, for the model it reaches, as `GET /v1/models` lists them
    /// (S-9.9, S-9.10; the conductor's ruling): an exact name first, then
    /// of several files with one public name the loaded one, else the
    /// first.
    pub(crate) fn router_list(&self, order: &[String]) -> RouterList {
        let local = self.known_in(order);
        let loaded = |name: &str| self.is_ready(name);
        let matcher = Matcher {
            local: &local,
            online: &[],
            aliases: &[],
            loaded: &loaded,
            code: &|_| None,
            forgiving: None,
        };
        let mut data: Vec<RouterModel> = Vec::new();
        for name in &local {
            let id = public_name(name);
            let reached = matcher.reach(&id, Forms::Plain) == Reached::Local(name.clone());
            if !reached || data.iter().any(|row| row.id == id) {
                continue;
            }
            data.push(RouterModel {
                id,
                object: "model",
                status: RouterStatus {
                    value: router_value(self.state(name).map(|(state, _)| state)),
                },
            });
        }
        RouterList {
            object: "list",
            data,
        }
    }

    /// `/health`'s `models` (S-4.15), each its public name and its state:
    /// the `[[local_model]]` entries `entries`, in the file's order, then
    /// every other local model whose state is not `unloaded`.
    pub(crate) fn health_models(&self, entries: &[String]) -> Vec<(String, &'static str)> {
        let state = |name: &str| self.state(name).map_or(State::Unloaded, |(state, _)| state);
        let configured = entries.iter().map(|name| (name.clone(), state(name)));
        let others = self
            .names()
            .into_iter()
            .filter(|name| !entries.contains(name))
            .map(|name| {
                let state = state(&name);
                (name, state)
            })
            .filter(|(_, state)| *state != State::Unloaded);
        configured
            .chain(others)
            .map(|(name, state)| (public_name(&name), state.name()))
            .collect()
    }
}

#[cfg(test)]
#[path = "router-tests.rs"]
mod tests;
