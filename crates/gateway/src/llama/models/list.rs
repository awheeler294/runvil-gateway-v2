//! What `GET /v1/models` lists (S-9.1, S-9.2, S-9.4, S-9.5, C-5.1, C-5.2):
//! the ready models with a known context, each under its public name
//! (S-9.9), in the library's order (the `[[local_model]]` entries in the
//! file's order, then the other local models, S-9.7), with its entry's own
//! fields and what its file said ([`super::fields`]); then the online
//! models in `[[model]]` order (S-9.3, S-16.3). No two entries share an
//! `id`: only the model a request naming it reaches keeps it
//! ([`Models::reached`]). Nothing is read from disk.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::{Listing, Models, State};
use crate::library::hide::{is_location, public_name};
use crate::llama::template::Thinking;
use crate::settings::online::OnlineModel;

/// Above this many bytes the list leaves out the fields beyond the
/// contract's (S-9.5).
const EXTRAS_LIMIT: usize = 48 * 1024;

/// The most Workshop's discovery proof reads of the list (C-2.2, S-9.5).
const DISCOVERY_LIMIT: usize = 65_536;

/// One entry of the list, in S-9.2's order.
#[derive(JsonSchema)]
#[schemars(rename = "ModelListEntry")]
#[derive(Serialize)]
pub(crate) struct ListEntry<'a> {
    /// The model's name, or the public name of a model named by its
    /// file's location (S-9.9).
    id: &'a str,
    object: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    created: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    owned_by: Option<&'static str>,
    kind: &'static str,
    description: &'a str,
    context: u32,
    thinking: Thinking,
    images: bool,
    parallel_tool_calls: bool,
    /// The entry's `max_output`, a whole number from 1 up; left out (never
    /// `null`) when the entry does not set it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "u64", range(min = 1))]
    max_output: Option<u64>,
    /// The entry's `default_temperature`, a number; left out (never `null`)
    /// when the entry does not set it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "f64")]
    default_temperature: Option<f64>,
    /// Its quant (S-9.16); left out when not known, or in a list over
    /// 48 KiB (S-9.5).
    #[serde(skip_serializing_if = "Option::is_none")]
    quant: Option<&'a str>,
    /// The context length in its file's header; left out when not known,
    /// or in a list over 48 KiB (S-9.5).
    #[serde(skip_serializing_if = "Option::is_none")]
    native_context: Option<u64>,
}

/// An online model's entry (S-9.3): its `[[model]]` entry's fields, with
/// the capability fields it sets.
#[derive(JsonSchema)]
#[schemars(rename = "OnlineModelListEntry")]
#[derive(Serialize)]
pub(crate) struct OnlineEntry<'a> {
    id: &'a str,
    object: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    created: Option<u64>,
    /// The id of the endpoint that serves it.
    #[serde(skip_serializing_if = "Option::is_none")]
    owned_by: Option<&'a str>,
    kind: &'a str,
    description: &'a str,
    /// Left out when its entry sets none.
    #[serde(skip_serializing_if = "Option::is_none")]
    context: Option<u64>,
    thinking: &'a str,
    /// `max_output`, `default_temperature`, `images`,
    /// `parallel_tool_calls`, `effort_levels`, `default_effort`,
    /// `adaptive_thinking`, `voices` and `provider`, those set.
    #[serde(flatten)]
    capabilities: &'a Map<String, Value>,
}

/// One entry of the list: a local model's or an online model's.
#[derive(JsonSchema)]
#[schemars(rename = "AnyModelListEntry")]
#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum Entry<'a> {
    /// A local model.
    Local(ListEntry<'a>),
    /// An online model.
    Online(OnlineEntry<'a>),
}

/// The model list (C-5.1).
#[derive(JsonSchema)]
#[schemars(rename = "ModelList")]
#[derive(Serialize)]
pub(crate) struct List<'a> {
    object: &'static str,
    data: Vec<Entry<'a>>,
}

/// A listed local model: its `id`, its context and its listing.
type Shown = (String, u32, Listing);

impl Models {
    /// The ready models with their listings and known contexts, each with
    /// its name, in the library's order `order` (a model it does not hold
    /// yet after those, in the order the states know it).
    fn ready_in(&self, order: &[String]) -> Vec<Shown> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut ready: Vec<Shown> = entries
            .iter()
            .filter(|entry| entry.state == State::Ready)
            .filter_map(|entry| {
                let listing = entry.listing.clone()?;
                Some((entry.name.clone(), listing.context?, listing))
            })
            .collect();
        drop(entries);
        ready.sort_by_key(|(name, _, _)| place(order, name));
        ready
    }

    /// What the list holds (S-9.1, S-9.4): each ready model under its
    /// public name, in order, one entry per `id`: a file's public name
    /// another model has as its own name (a local model in `order` or the
    /// states, or one of `online`) is left out, and of several files with
    /// one public name the first stays, as requests reach it.
    fn shown(&self, order: &[String], online: &[OnlineModel]) -> Vec<Shown> {
        let known = self.names();
        let named = |id: &str| {
            order.iter().chain(&known).any(|name| name == id)
                || online.iter().any(|model| model.name == id)
        };
        let mut shown: Vec<Shown> = Vec::new();
        for (name, context, listing) in self.ready_in(order) {
            let id = public_name(&name);
            let taken = id != name && named(&id);
            if !taken && !shown.iter().any(|(other, _, _)| *other == id) {
                shown.push((id, context, listing));
            }
        }
        shown
    }

    /// The `id`s `GET /v1/models` lists now for the local models, in its
    /// order (`models`, S-10.24), with the library's order `order` and the
    /// online models `online`.
    pub(crate) fn listed_ids(&self, order: &[String], online: &[OnlineModel]) -> Vec<String> {
        self.shown(order, online)
            .into_iter()
            .map(|(id, _, _)| id)
            .collect()
    }

    /// The name of the local model a request naming `given` reaches by
    /// S-9.10's steps 1 and 4, matched against the models the states know
    /// and the library's order `order`, reading nothing from disk: a model
    /// the states know by that exact name; none when a model the library
    /// knows has it but the states do not; else, of the models named by
    /// their location whose public name is `given` (exact text, S-9.9), the
    /// ready one, else the first, in the library's order.
    pub(crate) fn reached(&self, given: &str, order: &[String]) -> Option<String> {
        if self.find(given).is_some() {
            return Some(given.to_owned());
        }
        if order.iter().any(|name| name == given) {
            return None;
        }
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut named: Vec<(String, bool)> = entries
            .iter()
            .filter(|entry| {
                !entry.removed && is_location(&entry.name) && public_name(&entry.name) == given
            })
            .map(|entry| (entry.name.clone(), entry.state == State::Ready))
            .collect();
        drop(entries);
        named.sort_by_key(|(name, _)| place(order, name));
        let ready = named.iter().position(|(_, ready)| *ready).unwrap_or(0);
        named.into_iter().nth(ready).map(|(name, _)| name)
    }

    /// The body of `GET /v1/models` with no online models and the states'
    /// own order, for unit tests.
    #[cfg(test)]
    pub(crate) fn list_body(&self) -> Vec<u8> {
        self.list_with(&[], &self.names()).unwrap_or_default()
    }

    /// The body of `GET /v1/models` (C-5.1, S-9.1 to S-9.4): the local
    /// models in the library's order `order`, then the online models
    /// `online`; the extra fields left out when it would be over 48 KiB,
    /// and a warning, once per start, when it is still over 64 KiB (S-9.5);
    /// or why it could not be built.
    pub(crate) fn list_with(
        &self,
        online: &[OnlineModel],
        order: &[String],
    ) -> Result<Vec<u8>, String> {
        let listed = self.shown(order, online);
        let body = |extras: bool| {
            let local = listed.iter().map(|(id, context, listing)| {
                let fields = &listing.fields;
                Entry::Local(ListEntry {
                    id,
                    object: "model",
                    created: extras.then_some(self.0.created),
                    owned_by: extras.then_some("runvil-gateway"),
                    kind: fields.kind.name(),
                    description: &fields.description,
                    context: *context,
                    thinking: listing.thinking,
                    // Pictures are not built yet (feature 19).
                    images: false,
                    parallel_tool_calls: fields.parallel_tool_calls(),
                    max_output: fields.max_output,
                    default_temperature: fields.default_temperature,
                    quant: listing.file.quant.as_deref().filter(|_| extras),
                    native_context: listing.file.native_context.filter(|_| extras),
                })
            });
            let online = online.iter().map(|model| {
                Entry::Online(OnlineEntry {
                    id: &model.name,
                    object: "model",
                    created: extras.then_some(self.0.created),
                    owned_by: extras.then_some(model.endpoint.as_str()),
                    kind: &model.kind,
                    description: &model.description,
                    context: model.context,
                    thinking: &model.thinking,
                    capabilities: &model.capabilities,
                })
            });
            let data = local.chain(online).collect();
            serde_json::to_vec(&List {
                object: "list",
                data,
            })
            .map_err(|error| error.to_string())
        };
        let full = body(true)?;
        if full.len() <= EXTRAS_LIMIT {
            return Ok(full);
        }
        let small = body(false)?;
        if small.len() > DISCOVERY_LIMIT {
            self.warn_once(small.len());
        }
        Ok(small)
    }

    /// Warns that the list is `size` bytes, over what the discovery proof
    /// reads, unless that was already done since start (S-9.5); whether it
    /// warned now.
    pub(crate) fn warn_once(&self, size: usize) -> bool {
        if self.0.warned.swap(true, Ordering::Relaxed) {
            return false;
        }
        tracing::warn!(
            "the model list is {size} bytes; Workshop's discovery reads at most {DISCOVERY_LIMIT} bytes of it, so remove some online models or aliases"
        );
        true
    }
}

/// `name`'s place in the library's order `order`; past every place when
/// it holds none.
fn place(order: &[String], name: &str) -> usize {
    order
        .iter()
        .position(|known| known == name)
        .unwrap_or(usize::MAX)
}

#[cfg(test)]
#[path = "list-tests.rs"]
mod tests;
