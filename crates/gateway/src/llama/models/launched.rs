//! What a running model was started with, for `reload_required` and the
//! load route's restart (S-10.7): two loads are the same when they would
//! start the model server with the same command line and environment
//! (S-11.3). A running model's start is kept ([`Launched`]): the model file
//! (`source` as written, the conductor's ruling of 19.8), and its options
//! and environment, worked out again for the settings in effect now with
//! the same build's help and the same `[local]` memory settings as at its
//! start (S-10.7: only its entry, changed by an apply, and what load route
//! calls leave behind count; `[local]` changes take effect at the next
//! load). So the keys S-11.1 does not count as load settings, the sampling
//! defaults, and settings that pass nothing (a memory format the model
//! server would not take, `chat_template_file` under a `chat_template`)
//! never count, while the text of a `chat_template` does, even with the
//! same file (S-11.18). The list fields and `thinking` take effect at apply
//! ([`Models::refresh_listing`]). A removed entry's name is not found while
//! it waits to be unloaded (S-10.27).

use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use super::{Fields, Models, State};
use crate::llama::options::{Inputs, LoadOptions};
use crate::llama::template::Thinking;
use crate::settings::LocalModel;

/// How a running model's model server was started.
#[derive(Debug, Clone)]
pub(crate) struct Launched {
    /// The settings in effect it was started with.
    model: LocalModel,
    /// What its options were worked out from, besides them.
    inputs: Inputs,
    /// Its options and environment.
    options: LoadOptions,
    /// The model file it was started with, and the model server program
    /// (S-10.18's fingerprint).
    files: (PathBuf, PathBuf),
}

impl Launched {
    /// A start of `model` whose `options` came from `inputs`, from the
    /// model file and by the model server program `files` name.
    pub(crate) fn new(
        model: &LocalModel,
        inputs: Inputs,
        options: LoadOptions,
        (file, program): (&Path, &Path),
    ) -> Self {
        Self {
            model: model.clone(),
            inputs,
            options,
            files: (file.to_path_buf(), program.to_path_buf()),
        }
    }

    /// Its model file, program and command line, for saving its
    /// conversations (S-10.18).
    pub(crate) fn run(&self) -> (&Path, &Path, &LoadOptions) {
        (&self.files.0, &self.files.1, &self.options)
    }

    /// Its request slots: its `parallel`, else 1 (S-21.21, S-8.16).
    pub(crate) fn slots(&self) -> u32 {
        self.model.parallel.unwrap_or(1).max(1)
    }

    /// Whether a load of `now` would start the model server otherwise:
    /// another file, command line or environment (S-11.3).
    fn differs(&self, now: &LocalModel) -> bool {
        now.source != self.model.source || !self.inputs.options(now).same_start(&self.options)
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

    /// `name`'s model server is being started as `launched` says.
    pub(crate) fn launched_as(&self, name: &str, launched: Launched) {
        self.change(name, |entry| entry.launched = Some(launched));
    }

    /// [`Models::launched_as`] for the settings `model`, worked out
    /// with no help read and the default folders, for unit tests.
    #[cfg(test)]
    pub(crate) fn launched(&self, name: &str, model: &LocalModel) {
        let inputs = Inputs::default();
        let options = inputs.options(model);
        let nowhere = Path::new("");
        let launched = Launched::new(model, inputs, options, (nowhere, nowhere));
        self.launched_as(name, launched);
    }

    /// Whether `name` is ready and runs other than a load of `now`, its
    /// entry now, with what load route calls left behind (S-10.6), would
    /// start it (S-11.3); false for a model not running, or with no entry
    /// now.
    pub(crate) fn reload_required(&self, name: &str, now: Option<&LocalModel>) -> bool {
        now.is_some_and(|now| self.runs_otherwise(name, &self.in_effect(name, now.clone())))
    }

    /// Whether `name` is ready and a load of `model`, settings in effect,
    /// would start its model server otherwise than it runs (S-11.3,
    /// S-10.7).
    pub(crate) fn runs_otherwise(&self, name: &str, model: &LocalModel) -> bool {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let launched = entries
            .iter()
            .find(|entry| entry.name == name && entry.state == State::Ready)
            .and_then(|entry| entry.launched.clone());
        drop(entries);
        launched.is_some_and(|launched| launched.differs(model))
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
                let slots = entry.launched.as_ref().map_or(1, Launched::slots);
                (entry.name.clone(), context, slots)
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "launched-tests.rs"]
mod tests;
