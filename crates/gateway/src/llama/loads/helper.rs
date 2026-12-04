//! The default embedding helper's side of the loads (S-15.36, S-15.37,
//! S-15.40 to S-15.42): the embedding model in effect, adding the helper
//! on first need, its state and its own unload, and what choosing a model
//! would download. A split of [`super`] (its file would pass 500 lines).
//!
//! The helper is an entry of the library's model list and a marked entry
//! of the model states, in memory only and never written to any settings
//! file (S-15.37). It is added once whoever asks, and loads like any
//! `org/repo:QUANT` model does, but takes no room (S-10.13, see
//! [`super::room`]).

use std::time::Duration;

use super::Loads;
use crate::download::hub::Hub;
use crate::download::{list, pick, record};
use crate::http::error::ApiError;
use crate::llama::helper::Names;
use crate::llama::helper::routes::{EmbeddingState, Resolved};
use crate::settings::LocalModel;

/// How long working out what a choice would download may take (S-8.3).
const RESOLVE_LIMIT: Duration = Duration::from_secs(60);

impl Loads {
    /// Takes the embedding model setting `setting` (`[local]
    /// embedding_model` as written), fixed for the run (S-15.36).
    pub(crate) fn set_embedding_model(&self, setting: Option<String>) {
        *self
            .embedding_model
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = setting;
    }

    /// The embedding model in effect and what it is downloaded as.
    pub(crate) fn embedding_names(&self) -> Names {
        let setting = self
            .embedding_model
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        Names::of(setting.as_deref())
    }

    /// Adds the helper for the embedding model in effect when it is not
    /// there yet, running with `layers` as its fixed `--n-gpu-layers`
    /// (S-15.37), and gives its name. Requests arriving together all get
    /// the same helper, with the layers the first decided. Its entry has
    /// the embedding model's name, what is downloaded as its `source` and
    /// no other setting but its kind, which makes it an embedding model
    /// before its file is read (S-9.2).
    pub(crate) fn add_helper(&self, layers: i64) -> String {
        let names = self.embedding_names();
        if self.loader.models.is_replaced(&names.name) {
            // Still going after a replacement: no second entry of its name.
            return names.name;
        }
        // In the model list before it is marked, so whoever finds it
        // marked finds its entry.
        self.library.add_helper(LocalModel {
            name: names.name.clone(),
            source: names.download(),
            kind: Some("embedding".to_owned()),
            ..LocalModel::default()
        });
        self.loader.models.add_helper_once(&names.name, layers)
    }

    /// What an apply does to the helper (S-15.37, S-2.9): when a configured
    /// entry of its name took its place it is an ordinary model from now
    /// on; else, when `changed` (the embedding model's name or download, or
    /// its device, no longer matches), it is taken off the model list and
    /// its name is given, for [`Self::unload_replaced_helper`].
    pub(crate) fn apply_embedding(
        &self,
        changed: bool,
        configured: &[LocalModel],
    ) -> Option<String> {
        let models = &self.loader.models;
        let name = models.helper_name()?;
        if configured.iter().any(|entry| entry.name == name) {
            models.unmark_helper(&name);
            return None;
        }
        if !changed {
            return None;
        }
        self.library.remove_helper(&name);
        models.drop_helper(&name);
        Some(name)
    }

    /// Unloads the helper `name` an apply took off the list, even
    /// mid-reply (as the unload route's `force` does), then forgets it.
    pub(crate) async fn unload_replaced_helper(&self, name: &str) {
        if let Err(error) = self.unload_known(name, true).await {
            tracing::warn!("the replaced embedding helper \"{name}\" was not unloaded: {error:?}");
        }
        self.loader.models.forget(name);
    }

    /// Whether a model with exactly the embedding model's name is in the
    /// list and is no helper: a configured model answers as configured
    /// (S-15.36).
    pub(crate) fn embedding_configured(&self) -> bool {
        let name = self.embedding_names().name;
        self.loader.models.helper_layers(&name).is_none()
            && self
                .library
                .local_models()
                .iter()
                .any(|entry| entry.name == name)
    }

    /// S-15.40's answer.
    pub(crate) fn embedding_state(&self) -> EmbeddingState {
        let names = self.embedding_names();
        let default = Names::of(None);
        let models = &self.loader.models;
        let loaded = models.is_ready(&names.name);
        let helper_loaded = loaded
            || models
                .helper_name()
                .is_some_and(|helper| models.is_ready(&helper));
        EmbeddingState {
            custom: names.custom(),
            embedding_model: names.name,
            gguf_repo: names.gguf_repo,
            default_model: default.name,
            default_gguf_repo: default.gguf_repo,
            loaded,
            helper_loaded,
            device: self.loading().embedding_device.name(),
        }
    }

    /// Unloads the helper, even mid-reply (S-15.42); a configured model
    /// that answers for the setting is not touched.
    pub(crate) async fn unload_helper(&self) -> Result<(), ApiError> {
        match self.loader.models.helper_name() {
            Some(name) => self.unload_known(&name, true).await.map(|_| ()),
            None => Ok(()),
        }
    }

    /// What choosing `name` (its shape checked) as the embedding model
    /// would download, without downloading anything (S-15.41).
    pub(crate) async fn resolve(&self, name: &str) -> Resolved {
        let names = Names::of(Some(name));
        let failed = |reason: String| Resolved {
            model: name.to_owned(),
            repo: None,
            files: None,
            on_disk: false,
            size_bytes: None,
            error: Some(format!(
                "No GGUF embedder found for \"{name}\" in {}: {reason}",
                names.gguf_repo
            )),
        };
        let planned = tokio::time::timeout(RESOLVE_LIMIT, self.plan(&names)).await;
        match planned {
            Ok(Ok(planned)) => Resolved {
                model: name.to_owned(),
                repo: Some(names.gguf_repo.clone()),
                ..planned
            },
            Ok(Err(reason)) => failed(reason),
            Err(_) => failed(format!(
                "Hugging Face did not answer within {} seconds",
                RESOLVE_LIMIT.as_secs()
            )),
        }
    }

    /// The files of `names`' download as a download plans them: the file
    /// list from Hugging Face, each file looked for in the models folder;
    /// when the list cannot be had, a version found on the computer (the
    /// models folder or the Hugging Face cache, S-19) answers.
    async fn plan(&self, names: &Names) -> Result<Resolved, String> {
        let source = pick::parse_source(&names.download())?;
        let listed = async {
            let hub = Hub::new(&self.hub.base_url, None)?;
            let files = list::list(&hub, &source.org, &source.repo)
                .await
                .map_err(|error| error.text(&source.repo_name(), list::Advice::Settings))?;
            pick::version_files(&files, &source.quant)
        }
        .await;
        match listed {
            Ok(version) => {
                let folder = self.hub.models_dir.join(&source.org).join(&source.repo);
                let on_disk = version
                    .iter()
                    .all(|file| record::has_counted_copy(&folder, file));
                let size: u64 = version.iter().map(|file| file.size).sum();
                Ok(Resolved {
                    model: String::new(),
                    repo: None,
                    files: Some(version.into_iter().map(|file| file.path).collect()),
                    on_disk,
                    size_bytes: (!on_disk).then_some(size),
                    error: None,
                })
            }
            Err(reason) => {
                let found = self.find(Some(&names.download())).await;
                match found.ok().and_then(|target| target.file) {
                    Some(file) => Ok(Resolved {
                        model: String::new(),
                        repo: None,
                        files: Some(vec![repo_path(
                            &file,
                            &self.hub.models_dir.join(&source.org).join(&source.repo),
                        )]),
                        on_disk: true,
                        size_bytes: None,
                        error: None,
                    }),
                    None => Err(reason),
                }
            }
        }
    }
}

/// The path in the repo of `file`, a file of a version found on the
/// computer: below the repo's folder in the models folder, or below a
/// `snapshots/<revision>/` folder of the Hugging Face cache; else its name.
fn repo_path(file: &std::path::Path, repo_dir: &std::path::Path) -> String {
    let joined = |path: &std::path::Path| {
        path.components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/")
    };
    if let Ok(inside) = file.strip_prefix(repo_dir) {
        return joined(inside);
    }
    let parts: Vec<_> = file.components().collect();
    let snapshot = parts
        .iter()
        .position(|part| part.as_os_str() == "snapshots");
    if let Some(at) = snapshot.filter(|at| at + 2 < parts.len()) {
        return joined(&parts[at + 2..].iter().collect::<std::path::PathBuf>());
    }
    file.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "helper-tests.rs"]
mod tests;
