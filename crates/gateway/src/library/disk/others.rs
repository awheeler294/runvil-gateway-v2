//! Other apps' folders, only ever read: LM Studio's ([`super::lmstudio`],
//! S-19.10), Ollama's ([`super::ollama`], S-19.11) and Hermes'
//! ([`super::hermes`], S-19.13), in that order, and their library rows
//! (S-19.14).
//!
//! S-19.1: a folder whose text names another computer or a device
//! (S-2.18), or that is, or leads into, another app's private folder
//! (S-2.19), is skipped before any file call; every link on the way to it
//! is judged by its target's text first ([`followable`]). Each app's list
//! of folders keeps the folders that exist, once each by the path the disk
//! gives, spelled as listed ([`existing`]). The Gateway's own folder of
//! links to Ollama's files is never walked (R-56).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::super::known::{Known, file_title};
use super::folder::FolderModel;
use super::links::followable;
use super::ollama::OllamaModel;
use super::{hermes, lmstudio, ollama};
use crate::settings::protected::never_walked;

/// Other apps' folders, as the home folder and the environment place them.
#[derive(Debug, Clone, Default)]
pub(crate) struct OtherApps {
    /// LM Studio's settings file, `~/.lmstudio/settings.json`.
    pub(crate) lm_studio_settings: Option<PathBuf>,
    /// LM Studio's two usual models folders.
    pub(crate) lm_studio: Vec<PathBuf>,
    /// Ollama's folders.
    pub(crate) ollama: Vec<PathBuf>,
    /// Hermes' two models folders.
    pub(crate) hermes: Vec<PathBuf>,
    /// The Gateway's own folder of links to Ollama's files (S-19.12).
    pub(crate) links: PathBuf,
}

/// The folders of `folders` that exist and may be read, once each by the
/// path the disk gives, spelled as listed; never the Gateway's own link
/// folder `links`.
pub(crate) fn existing(folders: &[PathBuf], links: &Path) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    folders
        .iter()
        .filter(|folder| followable(folder) && !never_walked(folder, links))
        .filter(|folder| {
            std::fs::canonicalize(folder)
                .ok()
                .filter(|real| real.is_dir() && !never_walked(real, links))
                .is_some_and(|real| seen.insert(real))
        })
        .cloned()
        .collect()
}

/// A model found in a folder of LM Studio's (`added_by` `lmstudio`) or
/// Hermes' (`hermes`), as the library knows it (S-19.14).
pub(super) fn by_path(model: &FolderModel, added_by: &'static str) -> Known {
    let name = model.file.to_string_lossy().into_owned();
    let title = if added_by == "hermes" {
        hermes::title(&name)
    } else {
        file_title(&name)
    };
    Known {
        title,
        name,
        author: "local file".to_owned(),
        quant: "GGUF".to_owned(),
        repo: None,
        source_quant: None,
        files: Some(model.all_files()),
        size: model.size,
        location: Some("path"),
        removable: false,
        added_by,
        vision: model.projector.is_some(),
        context: None,
        ollama: None,
        link_folder: None,
        scan_folder: None,
    }
}

/// An Ollama tag as the library knows it (S-19.14).
pub(super) fn tag(model: &OllamaModel) -> Known {
    let files = &model.files;
    Known {
        name: model.tag.name(),
        title: format!("{}:{}", model.tag.repo, model.tag.tag),
        author: "ollama".to_owned(),
        quant: files.quant.clone().unwrap_or_else(|| "GGUF".to_owned()),
        repo: None,
        source_quant: None,
        files: Some(
            std::iter::once(&files.model)
                .chain(&files.projector)
                .cloned()
                .collect(),
        ),
        size: model.size,
        location: Some("path"),
        removable: false,
        added_by: "ollama",
        vision: files.projector.is_some(),
        context: None,
        ollama: Some(model.tag.clone()),
        link_folder: None,
        scan_folder: None,
    }
}

/// Every model in other apps' folders `apps`, in S-19.1's order, before
/// S-19.3 and S-19.5.
pub(super) fn found(apps: &OtherApps) -> Vec<Known> {
    let links = apps.links.as_path();
    let mut lm_studio: Vec<PathBuf> = apps
        .lm_studio_settings
        .iter()
        .filter_map(|settings| lmstudio::downloads_folder(settings))
        .collect();
    lm_studio.extend(apps.lm_studio.iter().cloned());
    let mut found: Vec<Known> = existing(&lm_studio, links)
        .iter()
        .flat_map(|folder| lmstudio::models(folder, links))
        .map(|model| by_path(&model, "lmstudio"))
        .collect();
    found.extend(
        existing(&apps.ollama, links)
            .iter()
            .flat_map(|folder| ollama::tags(folder, links))
            .map(|model| tag(&model)),
    );
    found.extend(
        existing(&apps.hermes, links)
            .iter()
            .flat_map(|folder| hermes::models(folder))
            .map(|model| by_path(&model, "hermes")),
    );
    found
}

#[cfg(test)]
#[path = "others-tests.rs"]
mod tests;
