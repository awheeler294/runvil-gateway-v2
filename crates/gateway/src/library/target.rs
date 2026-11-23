//! The local model a load, unload or load-progress route names (S-9.10,
//! S-9.11): its exact name, a location code (S-3.11), or the public name of
//! models named by their location, the loaded one first; and what loading
//! it takes. A `[[local_model]]` entry loads as written; a model found on
//! disk (a download, a file put into the models folder, a version in the
//! Hugging Face cache) loads from its file where it was found, with its
//! projector, never fetching anything (S-19.4), with an entry made for it
//! whose `source` is that file: 32,768 tokens, or its own maximum when that
//! is smaller, and its conversation memory at 8 bits (PLAN-MVP2.md, the
//! owner's answer to question 1, over S-11.4's 8,192). An Ollama tag loads
//! through links to its blobs (S-19.12, [`Source::Ollama`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::disk::ollama::Tag;
use super::hide::is_location;
use super::known::Known;
use super::{FOUND_CONTEXT, Library, facts};
use crate::settings::{FIRST_RUN_MEMORY_FORMAT, LocalModel, Written};

/// How long a load waits for its model file's header, which gives its
/// own maximum context.
const HEADER_WAIT: Duration = Duration::from_secs(60);

/// Where a model's files come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    /// A file on this computer (S-1.7).
    File,
    /// A Hugging Face model, `org/repo:QUANT`, downloaded when its files
    /// are missing (S-18).
    Hub(String),
    /// An `https` link with a `sha256` pin (S-18.37): its copy in the models
    /// folder, checked against the pin at each load and downloaded when
    /// missing or no longer matching.
    Link,
    /// An Ollama tag, loaded through links (S-19.12), its manifest read
    /// again when its load starts (S-19.46).
    Ollama(Box<Tag>),
}

/// A local model a route names, and what loading it takes.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    /// Its name (S-9.8).
    pub(crate) name: String,
    /// The entry it loads with.
    pub(crate) model: LocalModel,
    /// Where its files come from.
    pub(crate) source: Source,
    /// Its first model file, when every file is on the computer.
    pub(crate) file: Option<PathBuf>,
    /// Its projector (S-9.16), when on the computer.
    pub(crate) projector: Option<PathBuf>,
    /// For a version loaded with an entry made for it: its own context
    /// limit when below 32,768 tokens, for S-11.4's note (D-122).
    pub(crate) own_limit: Option<u32>,
}

/// What a route's name finds.
#[derive(Debug)]
pub(crate) enum Named {
    /// The model.
    Model(Box<Target>),
    /// No model has that name.
    NotFound,
    /// No name was given, and the Gateway knows other than one model.
    NotOne,
}

/// The context a model found on disk loads with (S-11.4): 32,768 tokens,
/// or its own maximum `native` from its header when that is smaller; a
/// header that cannot be read, or gives no maximum, means 32,768 (the
/// owner's answer, OVERNIGHT-DECISIONS.md 162).
pub(crate) fn found_context(native: Option<u64>) -> u64 {
    native
        .filter(|native| *native > 0)
        .map_or(FOUND_CONTEXT, |native| native.min(FOUND_CONTEXT))
}

/// The entry a model found on disk named `name` loads with (S-19.4): its
/// `source` is its file `file` (its name when it has none on disk), its
/// header giving `native` tokens at most. Its other keys are left out, so
/// the model list shows the defaults (S-9.2: `chat`, `""`).
fn downloaded_entry(name: &str, file: Option<&Path>, native: Option<u64>) -> LocalModel {
    let context = found_context(native);
    let eight_bits = || Some(Written::Text(FIRST_RUN_MEMORY_FORMAT.to_owned()));
    LocalModel {
        name: name.to_owned(),
        source: file.map_or_else(
            || name.to_owned(),
            |file| file.to_string_lossy().into_owned(),
        ),
        context: u32::try_from(context).ok(),
        cache_type_k: eight_bits(),
        cache_type_v: eight_bits(),
        ..LocalModel::default()
    }
}

impl Library {
    /// `name` as a caller is shown it: a location is given to programs
    /// holding the key as its location code (S-3.9); `paths` says the
    /// caller may see paths (the sign-in cookie).
    pub(crate) fn shown(&self, name: &str, paths: bool) -> String {
        if !paths && is_location(name) {
            self.codes.code(name).unwrap_or_default()
        } else {
            name.to_owned()
        }
    }

    /// Whether `name`'s running model server runs with settings other than
    /// those its `[[local_model]]` entry gives now (S-10.7, S-9.7); `added_by`
    /// is the library's. A model found on disk has no entry an apply changes.
    pub(crate) fn reload_required(&self, name: &str, added_by: &str) -> bool {
        if added_by != "config" {
            return false;
        }
        let entries = self.local_models();
        let entry = entries.iter().find(|model| model.name == name);
        self.models.reload_required(name, entry)
    }

    /// The model `given` names in `known`: its exact name, a location code,
    /// else a public name.
    pub(super) fn named(&self, known: Vec<Known>, given: &str) -> Option<Known> {
        let code = known.iter().position(|model| {
            model.name != given
                && is_location(&model.name)
                && self.codes.code(&model.name).as_deref() == Some(given)
        });
        let exact = known.iter().any(|model| model.name == given);
        match code {
            Some(at) if !exact => known.into_iter().nth(at),
            _ => self.lookup(known, given),
        }
    }

    /// The local model `given` names on the load routes, or with no name
    /// the only one the Gateway knows; or why the disk could not be read.
    /// The disk is waited for at most the library's wait in all.
    pub(crate) async fn target(self: Arc<Self>, given: Option<&str>) -> Result<Named, String> {
        let deadline = Instant::now() + self.wait;
        let mut known = self.current(deadline).await?;
        let found = match given {
            Some(given) => self.named(known, given),
            None if known.len() == 1 => known.pop(),
            None => return Ok(Named::NotOne),
        };
        let Some(known) = found else {
            return Ok(Named::NotFound);
        };
        let entries = self.local_models();
        let entry = entries.iter().find(|model| model.name == known.name);
        // An entry an apply removed is never loaded under its old name, not
        // even from a list read before the apply (S-10.27).
        if self.models.is_removed(&known.name) || (known.added_by == "config" && entry.is_none()) {
            return Ok(Named::NotFound);
        }
        let entry = entry.filter(|_| known.added_by == "config");
        let mut own_limit = None;
        let (model, source) = if let Some(entry) = entry {
            let source = match &known.repo {
                Some(repo) => Source::Hub(repo.clone()),
                None if crate::download::link::is_link(&entry.source) => Source::Link,
                None => Source::File,
            };
            (entry.clone(), source)
        } else {
            // Loads are slow anyway: the header gets longer than the list.
            let header = self
                .first_header(&known, Instant::now() + HEADER_WAIT)
                .await?;
            let native = facts::native_context(header.as_ref());
            own_limit = native
                .filter(|native| (1..FOUND_CONTEXT).contains(native))
                .and_then(|native| u32::try_from(native).ok());
            let file = known.files.as_ref().and_then(|files| files.first());
            let entry = downloaded_entry(&known.name, file.map(PathBuf::as_path), native);
            let source = known
                .ollama
                .clone()
                .map_or(Source::File, |tag| Source::Ollama(Box::new(tag)));
            (entry, source)
        };
        let files = known.files.unwrap_or_default();
        let projector = known.vision.then(|| files.last().cloned()).flatten();
        Ok(Named::Model(Box::new(Target {
            name: known.name,
            model,
            source,
            file: files.first().cloned(),
            projector,
            own_limit,
        })))
    }
}

#[cfg(test)]
#[path = "target-tests.rs"]
mod tests;
