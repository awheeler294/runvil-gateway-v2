//! What `GET /v1/models` lists (S-9.1, S-9.2, S-9.5, C-5.1, C-5.2): the
//! ready models with a known context, in the entries' order, one entry per
//! name, each with its entry's own fields ([`super::fields`]).

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use schemars::JsonSchema;
use serde::Serialize;

use super::{Listing, Models, State};
use crate::llama::template::Thinking;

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
}

/// The model list (C-5.1).
#[derive(JsonSchema)]
#[schemars(rename = "ModelList")]
#[derive(Serialize)]
pub(crate) struct List<'a> {
    object: &'static str,
    data: Vec<ListEntry<'a>>,
}

impl Models {
    /// The ready models with their listings and known contexts, in order:
    /// what the list holds.
    fn listed(&self) -> Vec<(String, u32, Listing)> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .filter(|entry| entry.state == State::Ready)
            .filter_map(|entry| {
                let listing = entry.listing.clone()?;
                Some((entry.name.clone(), listing.context?, listing))
            })
            .collect()
    }

    /// The `id`s `GET /v1/models` lists now, in its order (`models`,
    /// S-10.24).
    pub(crate) fn listed_ids(&self) -> Vec<String> {
        self.listed().into_iter().map(|(name, _, _)| name).collect()
    }

    /// The body of `GET /v1/models` (C-5.1, S-9.1, S-9.2): the extra fields
    /// left out when it would be over 48 KiB, and a warning, once per
    /// start, when it is still over 64 KiB (S-9.5).
    pub(crate) fn list_body(&self) -> Vec<u8> {
        let listed = self.listed();
        let body = |extras: bool| {
            let data = listed
                .iter()
                .map(|(name, context, listing)| {
                    let fields = &listing.fields;
                    ListEntry {
                        id: name,
                        object: "model",
                        created: extras.then_some(self.0.created),
                        owned_by: extras.then_some("runvil-gateway"),
                        kind: fields.kind.name(),
                        description: &fields.description,
                        context: *context,
                        thinking: listing.thinking,
                        // Pictures are not built yet (feature 19).
                        images: false,
                        parallel_tool_calls: fields.parallel_tool_calls,
                        max_output: fields.max_output,
                        default_temperature: fields.default_temperature,
                    }
                })
                .collect();
            serde_json::to_vec(&List {
                object: "list",
                data,
            })
            .unwrap_or_default()
        };
        let full = body(true);
        if full.len() <= EXTRAS_LIMIT {
            return full;
        }
        let small = body(false);
        if small.len() > DISCOVERY_LIMIT {
            self.warn_once(small.len());
        }
        small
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
