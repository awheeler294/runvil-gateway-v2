//! What a running model was started with, for `reload_required` (S-10.7):
//! true while its model server runs with load settings other than those
//! its `[[local_model]]` entry gives now, after an apply changed the entry
//! (S-2.9). A running model keeps its settings until it is loaded again;
//! the keys S-11.1 does not count as load settings (`kind`,
//! `description`, `thinking`, `max_output`, `parallel_tool_calls`,
//! `sha256`) and the sampling defaults take effect at apply, in the list
//! at once; `source` changes the file, so it counts (the conductor's
//! decision, 13.6 review)
//! ([`Models::refresh_listing`]). A removed entry's name is not found
//! while it waits to be unloaded (S-10.27).

use std::sync::PoisonError;

use super::{Fields, Models, State};
use crate::llama::template::Thinking;
use crate::settings::LocalModel;

/// `model` as far as a load uses it: the keys that are not load settings
/// (S-11.1) left out, and a blank `chat_template` as not set (S-11.18).
fn load_settings(model: &LocalModel) -> LocalModel {
    LocalModel {
        chat_template: model
            .chat_template()
            .map(|text| crate::settings::Written::Text(text.to_owned())),
        sha256: None,
        kind: None,
        description: None,
        thinking: None,
        max_output: None,
        parallel_tool_calls: None,
        default_temperature: None,
        ..model.clone()
    }
}

impl Models {
    /// Makes `name`, an entry an apply has (added or kept), known:
    /// `unloaded` when new (S-2.9), and no longer waiting to be removed.
    pub(crate) fn know(&self, name: &str) {
        self.change(name, |entry| entry.removed = false);
    }

    /// `name`'s entry was removed by an apply: no new request finds it,
    /// while those in progress go on (S-10.27).
    pub(crate) fn removing(&self, name: &str) {
        self.change(name, |entry| {
            entry.removed = true;
            entry.remembered = super::Kept::default(); // S-10.27
        });
    }

    /// Whether `name` waits to be removed.
    pub(crate) fn is_removed(&self, name: &str) -> bool {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .any(|entry| entry.name == name && entry.removed)
    }

    /// Forgets `name` once it is `unloaded` or `failed` and still waits
    /// to be removed (an apply adding it back keeps it, S-10.27).
    pub(crate) fn forget(&self, name: &str) {
        let mut entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries.retain(|entry| {
            entry.name != name
                || !entry.removed
                || !matches!(entry.state, State::Unloaded | State::Failed)
        });
        drop(entries);
        self.woken();
    }

    /// `name`'s model server is being started with the entry `model`.
    pub(crate) fn launched(&self, name: &str, model: &LocalModel) {
        self.change(name, |entry| entry.launched = Some(model.clone()));
    }

    /// Whether `name` is ready and runs with load settings other than those
    /// of `now`, its entry now, with what load route calls left behind
    /// (S-10.6); false for a model not running, or with no entry now.
    pub(crate) fn reload_required(&self, name: &str, now: Option<&LocalModel>) -> bool {
        let Some(now) = now else {
            return false;
        };
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries.iter().any(|entry| {
            entry.name == name
                && entry.state == State::Ready
                && entry.launched.as_ref().is_some_and(|launched| {
                    load_settings(launched)
                        != load_settings(&entry.remembered.upto(None).on(now.clone()))
                })
        })
    }

    /// A ready `name`'s list fields and `thinking`, which take effect at
    /// apply (S-11.1, S-9.2), from its entry `model` now.
    pub(crate) fn refresh_listing(&self, name: &str, model: &LocalModel) {
        let mut entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let ready = entries
            .iter_mut()
            .find(|entry| entry.name == name && entry.state == State::Ready);
        if let Some(entry) = ready {
            let embedding = entry
                .listing
                .as_ref()
                .is_some_and(|listing| listing.file.embedding);
            let fields = Fields::of(model, embedding);
            let template = entry.upstream.as_ref().and_then(|up| up.template.as_ref());
            let thinking = Thinking::of_kind(
                fields.kind,
                model.thinking.as_deref(),
                template.map(|template| template.kind),
            );
            if let Some(listing) = entry.listing.as_mut() {
                listing.thinking = thinking;
                listing.fields = fields;
            }
        }
        drop(entries);
        self.woken();
    }

    /// The ready local models, in order, each with the context its model
    /// server runs with and its request slots (S-21.21, decision 574): its
    /// `parallel` when started with one, else 1 until S-8.11 reads the
    /// model server's own count.
    pub(crate) fn serving(&self) -> Vec<(String, Option<u32>, u32)> {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .filter(|entry| {
                entry.state == State::Ready && entry.upstream.is_some() && !entry.removed
            })
            .map(|entry| {
                let context = entry.listing.as_ref().and_then(|listing| listing.context);
                let slots = entry
                    .launched
                    .as_ref()
                    .and_then(|model| model.parallel)
                    .unwrap_or(1)
                    .max(1);
                (entry.name.clone(), context, slots)
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "launched-tests.rs"]
mod tests;
