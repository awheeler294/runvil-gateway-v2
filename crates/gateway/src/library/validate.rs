//! What `POST /admin/validate-model` reads of a local model (S-9.20,
//! S-9.21): its file's header, remembered as model details remember it,
//! and, when asked, its built-in chat template, all without loading the
//! model. The file is checked as S-9.20's errors order them: it can be
//! opened (else `Unreadable`) and is GGUF (else `NotGguf`).

use std::path::Path;
use std::time::{Duration, Instant};

use super::gguf::{self, Header};
use super::shared::Outcome;
use super::target::{HEADER_WAIT, Source, Target};
use super::{Library, facts, file_title, left};
use std::sync::Arc;

/// What a model's file gives the validate answer (S-9.21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Facts {
    /// Whether it has a vision part (S-9.16).
    pub(crate) vision: bool,
    /// Whether it is an embedding model (S-9.16).
    pub(crate) embedding: bool,
    /// The header's context length; `None` without a file on disk.
    pub(crate) native_context: Option<u64>,
    /// The header's block count.
    pub(crate) layer_count: Option<u64>,
    /// The block count less the leading dense blocks when the model has
    /// experts, else 0; `None` without a file on disk.
    pub(crate) expert_layer_count: Option<u64>,
    /// The built-in chat template, when asked for and the file has one.
    pub(crate) chat_template: Option<String>,
    /// Its quantization, when known.
    pub(crate) quant: Option<String>,
    /// Whether its file is on the computer.
    pub(crate) downloaded: bool,
}

/// What reading a model's file found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Checked {
    /// A GGUF file, or no file on the computer yet.
    Facts(Box<Facts>),
    /// The file cannot be opened or read in time.
    Unreadable,
    /// The file is not GGUF.
    NotGguf,
}

/// The expert layers of `header` (S-9.21): `block_count` less the leading
/// dense blocks when it has experts, else 0.
fn expert_layers(header: &Header) -> u64 {
    if header.expert_count.unwrap_or(0) == 0 {
        return 0;
    }
    header
        .block_count
        .unwrap_or(0)
        .saturating_sub(header.leading_dense_block_count.unwrap_or(0))
}

/// Whether `open` says a file can be opened as a file, within `limit`: a
/// file that does not answer in time is unreadable (S-8.5, R-7). The
/// opener is a parameter so that a test can give one that never returns.
async fn opened(limit: Duration, open: impl FnOnce() -> bool + Send + 'static) -> bool {
    tokio::time::timeout(limit, tokio::task::spawn_blocking(open))
        .await
        .is_ok_and(|done| done.unwrap_or(false))
}

/// Whether `file` can be opened as a file.
fn can_open(file: &Path) -> bool {
    std::fs::File::open(file)
        .and_then(|opened| opened.metadata())
        .is_ok_and(|meta| meta.is_file())
}

impl Library {
    /// What `target`'s first file gives (S-9.21), `template` asking for the
    /// built-in chat template too. A model with no file on the computer
    /// gives only what its name gives.
    pub(crate) async fn validate_facts(
        self: &Arc<Self>,
        target: &Target,
        template: bool,
    ) -> Checked {
        let deadline = Instant::now() + HEADER_WAIT;
        let repo = match &target.source {
            Source::Hub(repo) => Some(repo.rsplit_once(':').map_or(repo.as_str(), |(r, _)| r)),
            _ => None,
        };
        let title = target
            .file
            .as_ref()
            .map(|file| file_title(&file.to_string_lossy()));
        let names: Vec<&str> = repo.into_iter().chain(title.as_deref()).collect();
        let mut header = None;
        let mut chat_template = None;
        if let Some(file) = &target.file {
            let path = file.clone();
            if !opened(left(deadline), move || can_open(&path)).await {
                return Checked::Unreadable;
            }
            let library = Arc::clone(self);
            let (key, path) = (file.clone(), file.clone());
            let read = move || library.header(&path);
            header = match self.reads.run(key, left(deadline), read).await {
                Outcome::Done(Some(header)) => Some(header),
                Outcome::Done(None) => return Checked::NotGguf,
                Outcome::Failed(_) | Outcome::TimedOut => return Checked::Unreadable,
            };
            if template {
                let (key, path) = (file.clone(), file.clone());
                let read = move || gguf::read_template(&path);
                chat_template = match self.templates.run(key, left(deadline), read).await {
                    Outcome::Done(text) => text,
                    Outcome::Failed(_) | Outcome::TimedOut => None,
                };
            }
        }
        Checked::Facts(Box::new(Facts {
            vision: target.projector.is_some(),
            embedding: facts::embedding(header.as_ref(), &names),
            native_context: facts::native_context(header.as_ref()),
            layer_count: header.as_ref().and_then(|header| header.block_count),
            expert_layer_count: header.as_ref().map(expert_layers),
            chat_template,
            quant: target.quant.clone().or_else(|| {
                header
                    .as_ref()
                    .and_then(|header| header.file_type)
                    .and_then(facts::file_type_name)
                    .map(str::to_owned)
            }),
            downloaded: target.file.is_some(),
        }))
    }
}

#[cfg(test)]
#[path = "validate-tests.rs"]
mod tests;
