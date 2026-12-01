//! A model's `chat_template` as the file its model server reads (S-11.18):
//! a split of [`super`] (its file would pass 500 lines).
//!
//! The file is `<home>/.runvil/runtime/chat-templates/override-<name>-<h>.jinja`
//! ([`path_for`]). It is written at each start of the model server, so a
//! replay on the processor (S-13.38) has it again after the card's start
//! was stopped; rewritten only when its text changed, through the safe
//! writer (S-2.33); and passed as `--chat-template-file <that path>` where
//! the load's options keep its place ([`Override::at`]). If it cannot be
//! written, a warning is logged and the model starts with its own template.
//!
//! It is deleted whenever the model stops: by the stop (unload, making
//! room, the Gateway stopping), when a crash is noticed (S-1.18), before
//! any new start of the model could write it again, and when the model
//! server is let go of. Only this file is ever deleted, never one the
//! settings name.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use sha2::{Digest, Sha256};

use crate::llama::options::LoadOptions;

/// A load's `chat_template`, to be written at each start (S-11.18).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Override {
    /// The file.
    pub(crate) path: PathBuf,
    /// The template.
    pub(crate) text: String,
    /// Where `--chat-template-file <path>` goes among the load's options.
    pub(crate) at: usize,
}

/// The file of model `name`'s `chat_template` in `folder`:
/// `override-<name>-<h>.jinja`, `<name>` with every character other than
/// a letter, a digit, `-` and `.` made `_` (letters read as ASCII ones),
/// `<h>` the first 8 hexadecimal digits of the SHA-256 of the name.
pub(crate) fn path_for(folder: &Path, name: &str) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let digest = Sha256::digest(name.as_bytes());
    let hash = digest.iter().take(4).fold(String::new(), |mut hash, byte| {
        let _ = write!(hash, "{byte:02x}");
        hash
    });
    folder.join(format!("override-{safe}-{hash}.jinja"))
}

/// Each file's current owner: the start that last wrote it. A stop deletes
/// the file only while it is still the owner, so a slow stop of an old
/// server never deletes the file a newer start of the same model wrote
/// (S-11.19). One lock covers an owner's change plus its write, and a
/// check plus its delete, so the two never interleave.
static OWNERS: LazyLock<Mutex<HashMap<PathBuf, u64>>> = LazyLock::new(Mutex::default);

/// The next start's number.
static STARTS: AtomicU64 = AtomicU64::new(1);

fn owners() -> MutexGuard<'static, HashMap<PathBuf, u64>> {
    OWNERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The template file a model server was started with, if any, and the
/// start's number; deleted once, by [`TemplateFile::remove`] or when let go
/// of, unless a newer start owns the file by then.
#[derive(Debug, Default)]
pub(crate) struct TemplateFile(Mutex<Option<(PathBuf, u64)>>);

impl TemplateFile {
    /// Deletes the file, if there is one still and this start still owns it.
    pub(crate) fn remove(&self) {
        let taken = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        let Some((path, start)) = taken else {
            return;
        };
        let mut owners = owners();
        if owners.get(&path) != Some(&start) {
            return;
        }
        owners.remove(&path);
        if let Err(error) = std::fs::remove_file(&path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(
                "the chat template file {} could not be deleted ({error})",
                path.display()
            );
        }
    }
}

impl Drop for TemplateFile {
    fn drop(&mut self) {
        self.remove();
    }
}

/// The options a start of model `name` with `options` gives its model
/// server, and the template file it wrote: `options`' own, with
/// `--chat-template-file <path>` in its place once the load's
/// `chat_template` is written; without it, and with a warning, when it
/// cannot be.
pub(crate) fn put(name: &str, options: &LoadOptions) -> (Vec<OsString>, TemplateFile) {
    let mut args = options.args.clone();
    let Some(template) = &options.template else {
        return (args, TemplateFile::default());
    };
    let start = STARTS.fetch_add(1, Ordering::Relaxed);
    let mut owners = owners();
    if let Err(error) = write_if_changed(&template.path, &template.text) {
        tracing::warn!(
            "model \"{name}\": its chat template could not be written to {} ({error}); it starts with its own template",
            template.path.display()
        );
        return (args, TemplateFile::default());
    }
    owners.insert(template.path.clone(), start);
    let at = template.at.min(args.len());
    args.splice(
        at..at,
        [
            OsString::from("--chat-template-file"),
            template.path.clone().into_os_string(),
        ],
    );
    (
        args,
        TemplateFile(Mutex::new(Some((template.path.clone(), start)))),
    )
}

/// Writes `text` to `path` unless it holds that text already.
fn write_if_changed(path: &Path, text: &str) -> std::io::Result<()> {
    if std::fs::read(path).is_ok_and(|bytes| bytes == text.as_bytes()) {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    crate::settings::safe_write::replace(path, text.as_bytes())
}

#[cfg(test)]
#[path = "template_file-tests.rs"]
mod tests;
