//! S-19.9: the GGUF files found in one folder (of the models folder,
//! S-19.8; later a scan folder, S-19.17, or LM Studio's folders, S-19.10).
//!
//! Entries in name order; files whose name ends `.gguf` (any letter case)
//! count; those whose name starts with `mmproj` (any letter case) are
//! projectors, the others models; a model whose name holds `-of-` counts
//! only when it holds `-00001-of-` (the first part of a split model, which
//! names it). When the folder holds exactly one model and some projectors,
//! that model gets the first projector whose name holds `-f16.`, else
//! `-bf16.`, else `-f32.` (any letter case), else the first in name order;
//! with several models, none gets a projector ([`pick`]).
//!
//! A split model's other parts found beside its first part
//! (`<prefix>-0000N-of-<NNNNN>.gguf`) go with it, so its size and files are
//! all of it (OVERNIGHT-DECISIONS.md, proposed). Folders are read only: a
//! file link is judged by its target's text before it is followed
//! ([`super::links`]); a folder link is never entered ([`entries`]).

use std::fs;
use std::path::{Path, PathBuf};

use super::links::followable;

/// What an entry of a folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A file, or a link to one that may be followed.
    File,
    /// A folder itself, not a link to one.
    Folder,
}

/// One model S-19.9 picks in a folder, by file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picked {
    /// The model's file name (a split model's first part).
    pub(crate) model: String,
    /// A split model's other parts found beside it, in order.
    pub(crate) parts: Vec<String>,
    /// Its projector's file name.
    pub(crate) projector: Option<String>,
}

/// One model found in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderModel {
    /// Its file (a split model's first part).
    pub(crate) file: PathBuf,
    /// A split model's other parts found beside it.
    pub(crate) parts: Vec<PathBuf>,
    /// Its projector.
    pub(crate) projector: Option<PathBuf>,
    /// Every file's size added up, the projector's included.
    pub(crate) size: u64,
}

impl FolderModel {
    /// Its file, its other parts, then its projector.
    pub(crate) fn all_files(&self) -> Vec<PathBuf> {
        std::iter::once(&self.file)
            .chain(&self.parts)
            .chain(&self.projector)
            .cloned()
            .collect()
    }
}

/// Whether `name` ends `.gguf`, any letter case.
fn is_gguf(name: &str) -> bool {
    name.len() >= 5
        && name
            .get(name.len() - 5..)
            .is_some_and(|end| end.eq_ignore_ascii_case(".gguf"))
}

/// The other parts of the split model whose first part is named `first`
/// (`<prefix>-00001-of-<NNNNN>.gguf`, five digits), among `names`.
fn other_parts(first: &str, names: &[&String]) -> Vec<String> {
    let lower = first.to_ascii_lowercase();
    let Some(at) = lower.find("-00001-of-") else {
        return Vec::new();
    };
    let prefix = first.get(..at).unwrap_or_default();
    let rest = first.get(at + "-00001-of-".len()..).unwrap_or_default();
    let count = rest
        .get(..5)
        .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_digit()));
    let Some(count) = count.and_then(|digits| digits.parse::<u32>().ok().map(|n| (digits, n)))
    else {
        return Vec::new();
    };
    let (digits, total) = count;
    let ending = rest.get(5..).unwrap_or_default();
    (2..=total)
        .map(|part| format!("{prefix}-{part:05}-of-{digits}{ending}"))
        .filter(|wanted| names.iter().any(|name| name.as_str() == wanted))
        .collect()
}

/// S-19.9 on the file names `names` of one folder, in name order.
pub(crate) fn pick(names: &[String]) -> Vec<Picked> {
    let gguf: Vec<&String> = names.iter().filter(|name| is_gguf(name)).collect();
    let (projectors, models): (Vec<&String>, Vec<&String>) = gguf
        .iter()
        .partition(|name| name.to_ascii_lowercase().starts_with("mmproj"));
    let models: Vec<&String> = models
        .into_iter()
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            !lower.contains("-of-") || lower.contains("-00001-of-")
        })
        .collect();
    let projector = match models.as_slice() {
        [_] => ["-f16.", "-bf16.", "-f32."]
            .iter()
            .find_map(|mark| {
                projectors
                    .iter()
                    .find(|name| name.to_ascii_lowercase().contains(mark))
            })
            .or_else(|| projectors.first())
            .map(|name| (*name).clone()),
        _ => None,
    };
    models
        .iter()
        .map(|model| Picked {
            model: (*model).clone(),
            parts: other_parts(model, &gguf),
            projector: projector.clone(),
        })
        .collect()
}

/// The entries of `folder` in name order, at most `budget` of them looked at
/// (taken from it): files (a link only when it may be followed and leads to
/// a file) and folders (never a link to one). Names that are not Unicode are
/// left out.
pub(crate) fn entries(folder: &Path, budget: &mut usize) -> Vec<(String, Kind)> {
    let Ok(read) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_unstable();
    names.truncate(*budget);
    *budget -= names.len();
    names
        .into_iter()
        .filter_map(|name| {
            // macOS metadata files are left out of every list (S-19.45).
            if crate::library::browse::is_metadata(&name) {
                return None;
            }
            let place = folder.join(&name);
            let meta = fs::symlink_metadata(&place).ok()?;
            let kind = if meta.file_type().is_symlink() {
                let leads =
                    followable(&place) && fs::metadata(&place).is_ok_and(|meta| meta.is_file());
                leads.then_some(Kind::File)?
            } else if meta.is_dir() {
                Kind::Folder
            } else {
                Kind::File
            };
            Some((name, kind))
        })
        .collect()
}

/// The size of the file at `path` (where a link leads), 0 when unknown.
fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |meta| meta.len())
}

/// The models in `folder` whose file names are `files` (in name order), by
/// S-19.9, at most `most`.
pub(crate) fn models(folder: &Path, files: &[String], most: usize) -> Vec<FolderModel> {
    pick(files)
        .into_iter()
        .take(most)
        .map(|picked| {
            let file = folder.join(&picked.model);
            let parts: Vec<PathBuf> = picked.parts.iter().map(|part| folder.join(part)).collect();
            let projector = picked.projector.map(|name| folder.join(name));
            let size = std::iter::once(&file)
                .chain(&parts)
                .chain(&projector)
                .fold(0u64, |sum, path| sum.saturating_add(size(path)));
            FolderModel {
                file,
                parts,
                projector,
                size,
            }
        })
        .collect()
}

/// The files among `entries`, by name.
pub(crate) fn files(entries: &[(String, Kind)]) -> Vec<String> {
    entries
        .iter()
        .filter(|(_, kind)| *kind == Kind::File)
        .map(|(name, _)| name.clone())
        .collect()
}

#[cfg(test)]
#[path = "folder-tests.rs"]
mod tests;
