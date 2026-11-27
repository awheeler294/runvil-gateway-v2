//! Scan folders (S-19.15, S-19.17), only ever read: nothing in them is
//! created, written, renamed or deleted.
//!
//! The folders are `[local] scan_dirs` (each with its `subfolders`
//! switch), then the `--scan-dir` folders of this run (S-1.5), which get
//! S-19.16's steps on disk first ([`checked_on_disk`]). A folder whose
//! text names another computer or a device, or that is, or leads into,
//! another app's private folder, is skipped before any file call; every
//! link on the way is judged by its target's text first ([`followable`]).
//! The folders that exist are kept once each, by the path the disk gives
//! (S-19.1).
//!
//! In each folder, in S-19.17's order, each file found once, at most
//! [`MODELS`] models: (1) Hugging Face caches inside it (the folder itself
//! and its `hub` folder, [`hf_cache`]); (2) the Gateway's download records
//! two levels down ([`super::super::found::recorded`]); (3) the GGUF walk:
//! the folder's own files, and with `subfolders` every folder below it, at
//! most [`ENTRIES`] entries looked at, S-19.9's rules for each folder,
//! skipping the models folder; (4) LM Studio's layout one and two folders
//! down ([`lmstudio`]), also with `subfolders` off; (5) an Ollama layout
//! ([`ollama`]). Each model is named by its first file's full path, except
//! an Ollama tag (`ollama/<repo>:<tag>`); all are `added_by` `scan_folder`
//! (S-19.14). The walk never enters another app's private folder or link
//! folder, nor the Gateway's own folder of links to Ollama's files
//! ([`never_walked`]), and never follows a folder link.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;

use super::super::known::{Known, normalised};
use super::folder::{self, FolderModel, Kind};
use super::links::{followable, plain};
use super::others::{by_path, tag};
use super::{hf_cache, lmstudio, ollama};
use crate::settings::protected::{
    PRIVATE_REASON, is_at_or_inside, is_private, never_walked, private_problem, system_folders,
};
use crate::settings::scan_dirs::{NETWORK, early_reason, early_refusal, late_refusal};

/// The most models listed from one scan folder (S-19.9, S-19.17).
pub(crate) const MODELS: usize = 200;

/// The most entries the GGUF walk looks at in one scan folder (S-19.17).
pub(crate) const ENTRIES: usize = 2_000;

/// How many folders below a scan folder the GGUF walk goes, as a safety
/// net (the 2,000 entries usually end it first).
const DEPTH: usize = 64;

/// What the library calls a scan folder's model (S-19.14).
const ADDED_BY: &str = "scan_folder";

/// The name `--scan-dir` refusals give the folder's setting.
pub(crate) const COMMAND_LINE: &str = "--scan-dir";

/// Where a scan folder comes from (S-1.5, S-19.18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ScanFolderSource")]
pub(crate) enum FolderSource {
    /// `[local] scan_dirs` in the settings file.
    File,
    /// `--scan-dir`, for this run only.
    CommandLine,
}

/// One scan folder (S-19.15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScanDir {
    /// The folder, as placed.
    pub(crate) path: PathBuf,
    /// Whether every folder below it is searched too.
    pub(crate) subfolders: bool,
    /// The folder as written, without surrounding spaces (S-19.18).
    pub(crate) written: String,
    /// Where it comes from.
    pub(crate) source: FolderSource,
}

impl ScanDir {
    /// The `[local] scan_dirs` folder at `path`, written as placed, for the
    /// tests.
    #[cfg(test)]
    pub(crate) fn in_file(path: &Path, subfolders: bool) -> Self {
        Self {
            path: path.to_path_buf(),
            subfolders,
            written: path.to_string_lossy().into_owned(),
            source: FolderSource::File,
        }
    }

    /// Whether `path`, written one way (letter case ignored on Windows),
    /// is this folder.
    pub(crate) fn is(&self, path: &Path) -> bool {
        normalised(&self.path) == normalised(path)
    }
}

/// A model found in a scan folder, with what S-19.5 judges it by.
#[derive(Debug, Clone)]
pub(super) struct Found {
    /// The model as the library knows it.
    pub(super) known: Known,
    /// Its repo (`org/repo`), for a cache version or an Ollama tag.
    pub(super) repo: Option<String>,
    /// Its snapshot folder, for a cache version.
    pub(super) snapshot: Option<PathBuf>,
}

/// All of S-19.16's steps, in its order, for the `--scan-dir` folder
/// written `text`, placed at `placed` (`~` read, a relative folder read
/// from its base): 1 to 3 on the text, 5 and 6 on disk, 7 and 8 on the text,
/// 9 and 10 on disk, with the system's variables read through `var`. Gives
/// the folder as the disk resolves it, or the refusal's message. A link on
/// the way that may not be followed is refused with step 2's words, before
/// it is followed.
pub(crate) fn checked_on_disk(
    text: &str,
    placed: &Path,
    var: &dyn Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, String> {
    checked_against(
        text,
        placed,
        FolderSource::CommandLine,
        &system_folders(var),
    )
}

/// [`checked_on_disk`] for a folder from `source`, with the system folders
/// `systems` (S-2.19): a `[local] scan_dirs` folder's step 3 message is
/// S-2.19's without its leading `local.scan_dirs (<folder>)`, which its
/// problem starts with. Needs nothing borrowed, so it can run on a thread
/// of its own (a staged folder on a slow drive).
pub(crate) fn checked_against(
    text: &str,
    placed: &Path,
    source: FolderSource,
    systems: &[PathBuf],
) -> Result<PathBuf, String> {
    let text = text.trim();
    let private = || match source {
        FolderSource::CommandLine => private_problem(COMMAND_LINE, text),
        FolderSource::File => PRIVATE_REASON.to_owned(),
    };
    let early = match source {
        FolderSource::CommandLine => early_refusal(COMMAND_LINE, text),
        FolderSource::File => early_reason(text),
    };
    if let Some(message) = early {
        return Err(message);
    }
    // A drive letter with no device now (a network drive not connected) is
    // answered from the table, never touched.
    if crate::library::browse::drives::without_device(placed) {
        return Err("Path does not exist".to_owned());
    }
    if !followable(placed) {
        return Err(NETWORK.to_owned());
    }
    let resolved = match fs::canonicalize(placed) {
        Ok(resolved) => resolved,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err("Path does not exist".to_owned());
        }
        Err(_) => return Err("Path is not readable".to_owned()),
    };
    let Some(resolved) = plain(&resolved) else {
        return Err(NETWORK.to_owned());
    };
    if is_private(&resolved) {
        return Err(private());
    }
    if !resolved.is_dir() {
        return Err("Path must be a directory, not a file".to_owned());
    }
    if let Some(message) = late_refusal(text) {
        return Err(message);
    }
    if let Some(system) = systems
        .iter()
        .find(|system| is_at_or_inside(&resolved, system))
    {
        return Err(format!("Path under {} is not allowed", system.display()));
    }
    if fs::read_dir(&resolved).is_err() {
        return Err("Path is not readable".to_owned());
    }
    Ok(resolved)
}

/// Every model in the scan folders `dirs`, in order, before S-19.3 and
/// S-19.5, skipping the models folder `models_dir` and never entering the
/// Gateway's own link folder `links`; each folder looked at with no time
/// limit (the library's own looks have one, [`super::scan_looks`]).
#[cfg(test)]
pub(super) fn found(dirs: &[ScanDir], models_dir: &Path, links: &Path) -> Vec<Found> {
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for (real, models) in dirs.iter().filter_map(|dir| look(dir, models_dir, links)) {
        if seen.insert(real) {
            all.extend(models);
        }
    }
    all
}

/// One look at the scan folder `dir`: the folder as the disk gives it and
/// its models (S-19.17), or nothing when it is not looked in (another
/// computer or a device, the Gateway's own link folder, not a folder now).
pub(super) fn look(
    dir: &ScanDir,
    models_dir: &Path,
    links: &Path,
) -> Option<(PathBuf, Vec<Found>)> {
    if !followable(&dir.path) || never_walked(&dir.path, links) {
        return None;
    }
    let real = fs::canonicalize(&dir.path)
        .ok()
        .filter(|real| real.is_dir() && !never_walked(real, links))?;
    Some((real, in_folder(dir, models_dir, links)))
}

/// The models found so far in one scan folder, and their files.
#[derive(Default)]
struct Taken {
    /// The models, in order.
    found: Vec<Found>,
    /// Every file of theirs, written one way.
    files: HashSet<String>,
}

impl Taken {
    /// Whether `path` is a file of a model already found.
    fn has(&self, path: &Path) -> bool {
        self.files.contains(&normalised(path))
    }

    /// Adds `known` with its model files, unless one is already taken. A
    /// projector is never counted: versions may share one.
    fn add(&mut self, known: Known, repo: Option<String>, snapshot: Option<PathBuf>) {
        let all = known.files.as_deref().unwrap_or_default();
        let models = if known.vision {
            all.len().saturating_sub(1)
        } else {
            all.len()
        };
        let files: Vec<String> = all
            .iter()
            .take(models)
            .map(|file| normalised(file))
            .collect();
        if files.iter().any(|file| self.files.contains(file)) {
            return;
        }
        self.files.extend(files);
        self.push(known, repo, snapshot);
    }

    /// Adds `known` whatever files it shares: two Ollama tags sharing one
    /// file are two models (S-19.1).
    fn push(&mut self, known: Known, repo: Option<String>, snapshot: Option<PathBuf>) {
        self.found.push(Found {
            known,
            repo,
            snapshot,
        });
    }

    /// Adds the model found in a folder by its first file's path.
    fn add_file(&mut self, model: &FolderModel) {
        self.add(by_path(model, ADDED_BY), None, None);
    }
}

/// The model files `files` (first file first) and `projector` as a folder
/// model of `size` bytes, when there is a first file.
fn as_folder_model(
    files: &[PathBuf],
    projector: Option<&PathBuf>,
    size: u64,
) -> Option<FolderModel> {
    let (file, parts) = files.split_first()?;
    Some(FolderModel {
        file: file.clone(),
        parts: parts.to_vec(),
        projector: projector.cloned(),
        size,
    })
}

/// The models in the scan folder `dir`, in S-19.17's order, at most
/// [`MODELS`].
fn in_folder(dir: &ScanDir, models_dir: &Path, links: &Path) -> Vec<Found> {
    let folder = dir.path.as_path();
    let mut taken = Taken::default();
    for cache in [folder.to_path_buf(), folder.join("hub")] {
        for version in hf_cache::versions(&cache) {
            let Some(model) =
                as_folder_model(&version.files, version.projector.as_ref(), version.size)
            else {
                continue;
            };
            let repo = format!("{}/{}", version.org, version.repo);
            taken.add(
                by_path(&model, ADDED_BY),
                Some(repo),
                Some(version.snapshot),
            );
        }
    }
    for version in super::super::found::recorded(folder) {
        if let Some(model) =
            as_folder_model(&version.files, version.projector.as_ref(), version.size)
        {
            taken.add_file(&model);
        }
    }
    let mut budget = ENTRIES;
    let walk = Walk {
        deeper: dir.subfolders,
        models_dir,
        links,
    };
    let mut walked = Vec::new();
    walk.folder(folder, &mut budget, &taken, &mut walked);
    for model in &walked {
        taken.add_file(model);
    }
    for model in lmstudio::models(folder, links) {
        if !is_at_or_inside(&model.file, models_dir) {
            taken.add_file(&model);
        }
    }
    for model in ollama::tags(folder, links) {
        let mut known = tag(&model);
        known.added_by = ADDED_BY;
        taken.push(known, Some(model.tag.repo.clone()), None);
    }
    taken.found.truncate(MODELS);
    for found in &mut taken.found {
        found.known.scan_folder = Some(folder.to_path_buf());
    }
    taken.found
}

/// S-19.17's GGUF walk in one scan folder.
struct Walk<'a> {
    /// Whether every folder below is searched (`subfolders`).
    deeper: bool,
    /// The models folder, whose files and folders are skipped.
    models_dir: &'a Path,
    /// The Gateway's own link folder, never entered.
    links: &'a Path,
}

impl Walk<'_> {
    /// The models in `top` (files `taken` already has left out) and, when
    /// deeper, in every folder below it down to [`DEPTH`] folders, depth
    /// first in name order, into `out`. Walked with a list of folders still
    /// to look at, never by calling itself.
    fn folder(&self, top: &Path, budget: &mut usize, taken: &Taken, out: &mut Vec<FolderModel>) {
        let mut pending = vec![(top.to_path_buf(), 0usize)];
        while let Some((folder, depth)) = pending.pop() {
            if is_at_or_inside(&folder, self.models_dir) {
                continue;
            }
            let listed = folder::entries(&folder, budget);
            let names: Vec<String> = folder::files(&listed)
                .into_iter()
                .filter(|name| !taken.has(&folder.join(name)))
                .collect();
            out.extend(folder::models(&folder, &names, usize::MAX));
            if !self.deeper || depth >= DEPTH {
                continue;
            }
            // Last first, so the first folder is looked at next.
            for (name, kind) in listed.iter().rev() {
                let inner = folder.join(name);
                if *kind == Kind::Folder && !never_walked(&inner, self.links) {
                    pending.push((inner, depth + 1));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "scan-tests.rs"]
mod tests;
