//! Downloading the start-up profile's Hugging Face models (S-1.2, S-18).
//!
//! Once the llama.cpp start-up work has ended (S-1.1 steps 6 and 7), the
//! same background thread takes each local model the profile names, in
//! order. A model whose `source` is `org/repo:QUANT` first has its files
//! made sure of (S-18.2 steps 1 to 3): the repo's file list is read
//! ([`list`], S-17.3), the version's files picked ([`pick`], S-17.16),
//! files with a counted copy in the models folder kept ([`record`],
//! S-17.18), and the others fetched one after another ([`fetch`], S-18.3
//! to S-18.5) into `<models>/<org>/<repo>/<path>` (S-18.1). Then the
//! download record is written (S-18.6). Talking to Hugging Face is
//! [`hub`] (S-17.4).
//!
//! While that runs, the model is listed in `loading_models` of
//! `GET /admin/status` (S-10.24) and the progress summary is busy with
//! `Downloading <name>`, or `Downloading <name> <p>%` while the total is
//! known and below done (S-18.35). The load uses the Gateway's own token,
//! `[hf] token`, else `HF_TOKEN` (S-18.13). When no model server program was
//! found, the model's load fails at once with the reason and nothing is
//! downloaded (S-1.4). Starting the model server is milestone 2.3: here the
//! load ends with the log line `model "<name>": its file is ready at
//! <path>`. Models are kept in `<home>/.runvil/gateway-v2/models` (PLAN.md,
//! the owner's decision 1); the Hugging Face cache is never read or written.

pub(crate) mod fetch;
pub(crate) mod hub;
pub(crate) mod list;
pub(crate) mod pick;
pub(crate) mod record;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use crate::llama::install::percent;
use crate::progress::{Progress, Summary};
use crate::settings::LocalModel;
use hub::Hub;
use pick::HfSource;

/// The local models whose files are being made sure of now, by name, for
/// `loading_models` (S-10.24); clones share it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Loading(Arc<Mutex<Vec<String>>>);

impl Loading {
    /// The names, in the order their downloads started.
    pub(crate) fn names(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn add(&self, name: &str) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(name.to_owned());
    }

    fn remove(&self, name: &str) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|listed| listed != name);
    }
}

/// What the start-up downloads need.
#[derive(Debug, Clone)]
pub(crate) struct StartUp {
    /// The models folder.
    pub(crate) models_dir: PathBuf,
    /// `[hf] base_url`.
    pub(crate) hf_base_url: String,
    /// The Gateway's own Hugging Face token (S-18.13), if any.
    pub(crate) token: Option<String>,
    /// The `[[local_model]]` entries.
    pub(crate) local_models: Vec<LocalModel>,
    /// The profile's `models`, in order.
    pub(crate) profile_models: Vec<String>,
    /// The progress summary.
    pub(crate) progress: Progress,
    /// The models whose files are being made sure of.
    pub(crate) loading: Loading,
}

/// The progress text while `name` downloads: `done` of `total` bytes, the
/// total unknown while `None` (S-18.35).
pub(crate) fn progress_text(name: &str, done: u64, total: Option<u64>) -> String {
    match total {
        Some(total) if total > 0 && done < total => {
            format!("Downloading {name} {}%", percent(done, total))
        }
        _ => format!("Downloading {name}"),
    }
}

/// Whether `source` names a file on this computer or a link rather than a
/// Hugging Face model: a link, a location (S-9.8) or a `.gguf` file.
fn is_path_or_link(source: &str) -> bool {
    let bytes = source.as_bytes();
    source.starts_with("https://")
        || source.starts_with("http://")
        || source.starts_with(['/', '\\'])
        || (bytes.first().is_some_and(u8::is_ascii_alphabetic)
            && bytes.get(1) == Some(&b':')
            && matches!(bytes.get(2), Some(b'\\' | b'/')))
        || source.to_ascii_lowercase().ends_with(".gguf")
}

/// Start-up step 8 (S-1.1, S-1.2) as far as milestone 2.2 goes: makes sure
/// of the files of each profile model whose source is a Hugging Face model,
/// one at a time. `program` is the model server program, or why there is
/// none.
pub(crate) fn start_up_models(start: &StartUp, program: &Result<PathBuf, String>) {
    for name in &start.profile_models {
        let Some(model) = start.local_models.iter().find(|model| &model.name == name) else {
            tracing::error!("model \"{name}\": the profile names no [[local_model]] of that name");
            continue;
        };
        if let Err(reason) = program {
            tracing::error!("model \"{name}\": {reason}");
            continue;
        }
        if is_path_or_link(&model.source) {
            continue;
        }
        start.loading.add(name);
        let busy = |text: String| start.progress.set(Summary { busy: true, text });
        busy(progress_text(name, 0, None));
        let made_sure = in_runtime(start, name, &model.source);
        start.loading.remove(name);
        start.progress.set(Summary::default());
        match made_sure {
            Ok(file) => tracing::info!("model \"{name}\": its file is ready at {}", file.display()),
            Err(reason) => tracing::error!("model \"{name}\": {reason}"),
        }
    }
}

/// Makes sure of `source`'s files for the model `name` on a runtime of its
/// own; the first model file.
fn in_runtime(start: &StartUp, name: &str, source: &str) -> Result<PathBuf, String> {
    let source = pick::parse_source(source)?;
    let hub = Hub::new(&start.hf_base_url, start.token.as_deref())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("cannot start the download's async runtime ({error})"))?;
    let mut on_progress = |done: u64, total: u64| {
        start.progress.set(Summary {
            busy: true,
            text: progress_text(name, done, Some(total)),
        });
    };
    runtime.block_on(ensure_files(
        &hub,
        &start.models_dir,
        &source,
        &mut on_progress,
    ))
}

/// Makes sure every file of `source`'s version is in `models_dir` (S-18.2
/// steps 1 to 3, then the record of step 4), telling `progress` the bytes
/// on the computer and the total. Returns the first model file.
pub(crate) async fn ensure_files(
    hub: &Hub,
    models_dir: &Path,
    source: &HfSource,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let repo = source.repo_name();
    let files = list::list(hub, source).await?;
    let version = pick::version_files(&files, &source.quant)?;
    let repo_dir = models_dir.join(&source.org).join(&source.repo);
    let total: u64 = version.iter().map(|file| file.size).sum();
    let mut done = 0;
    progress(done, total);
    for file in &version {
        let target = record::inside(&repo_dir, &file.path);
        if !record::has_counted_copy(&repo_dir, file) {
            if let Some(folder) = target.parent() {
                fs::create_dir_all(folder)
                    .map_err(|error| format!("saving {}: {error}", folder.display()))?;
            }
            let wanted = fetch::Wanted {
                repo: &repo,
                file,
                target: &target,
            };
            fetch::fetch(hub, wanted, &mut |have| progress(done + have, total)).await?;
        }
        done += file.size;
        progress(done, total);
    }
    record::write(&repo_dir, &source.quant, &version);
    version
        .first()
        .map(|file| record::inside(&repo_dir, &file.path))
        .ok_or_else(|| format!("{repo} has no file for quant \"{}\"", source.quant))
}

#[cfg(test)]
#[path = "download-tests.rs"]
mod tests;
