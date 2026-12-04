//! A local model's built-in chat template, `GET
//! /admin/model-chat-template?model=` (S-9.19): the header's
//! `tokenizer.chat_template` of the model's first file, read without
//! loading it. The model is named as S-9.11 says for the route (an exact
//! name, an alias or a public name; no forgiving names), the file found as
//! model details find it, and the read waits for the disk at most the
//! library's wait, one read at a time per file ([`super::shared`]).

use std::sync::Arc;
use std::time::Instant;

use super::names::Forms;
use super::shared::Outcome;
use super::{Library, gguf, left};

impl Library {
    /// The built-in chat template of the local model `given` names (S-9.19):
    /// `None` when it names none, its file is not on disk, the header has
    /// none or it is over 512 KiB, or the disk did not answer in time; or
    /// why the disk could not be read.
    pub(crate) async fn chat_template(
        self: Arc<Self>,
        given: &str,
    ) -> Result<Option<String>, String> {
        let deadline = Instant::now() + self.wait;
        let known = self.current(deadline).await?;
        let Ok(Some(known)) = self.named(known, given, Forms::Aliases, false) else {
            return Ok(None);
        };
        let Some(file) = known.files.and_then(|files| files.into_iter().next()) else {
            return Ok(None);
        };
        let key = file.clone();
        let read = move || gguf::read_template(&file);
        match self.templates.run(key, left(deadline), read).await {
            Outcome::Done(template) => Ok(template),
            Outcome::Failed(reason) => Err(reason),
            Outcome::TimedOut => Ok(None),
        }
    }
}

impl Library {
    /// What S-5.23 reads of the first file of the local model `given`
    /// names: its vocabulary's delimiter-shaped tokens, special tokens and
    /// template, read as [`gguf::read_source`] says, one read at a time per
    /// file. `Ok(None)` when it names no model, its file is not on disk or
    /// is not GGUF; `Err` when the disk could not be read in time, so a
    /// caller does not keep what it built without it.
    pub(crate) async fn control_source(
        self: Arc<Self>,
        given: &str,
    ) -> Result<Option<gguf::Source>, String> {
        let deadline = Instant::now() + self.wait;
        let known = self.current(deadline).await?;
        let Ok(Some(known)) = self.named(known, given, Forms::Aliases, false) else {
            return Ok(None);
        };
        let Some(file) = known.files.and_then(|files| files.into_iter().next()) else {
            return Ok(None);
        };
        let key = file.clone();
        let read = move || gguf::read_source(&file);
        match self.word_sources.run(key, left(deadline), read).await {
            Outcome::Done(source) => Ok(source),
            Outcome::Failed(reason) => Err(reason),
            Outcome::TimedOut => Err("the disk did not answer in time".to_owned()),
        }
    }
}

#[cfg(test)]
#[path = "template-tests.rs"]
mod tests;
