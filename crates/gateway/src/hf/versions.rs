//! A repo's versions with their sizes and what is already on the computer
//! (S-17.16 to S-17.21), from its file list (S-17.3) and the copies in the
//! models folder and the Hugging Face cache ([`Copies`], S-17.18; the 99%
//! rule and `has_update` look in the models folder only yet). Helper files
//! (S-15.28), download marks' way of fetching and the list built from the
//! disk when Hugging Face cannot be read (S-17.22) come later.
//!
//! Every version gets its row. As a safety net against a hostile list, a
//! list with more than [`MAX_MODEL_FILES`] model files is refused with the
//! version list's own error (OVERNIGHT-DECISIONS.md, entry 32), and the
//! files are put in lower case once, so the work stays small.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use schemars::JsonSchema;
use serde::Serialize;

use crate::download::fetch::part_path;
use crate::download::label::{file_label, preferred, valid_version};
use crate::download::list::RepoFile;
use crate::download::pick::{
    holds_lower_quant, is_model_file, is_projector, pick_among, projector,
};
use crate::download::record::{Copies, inside};
use crate::library::found::marked;

/// The most model files a list may have: a safety net far above any real
/// repo (the largest have a few hundred).
pub(super) const MAX_MODEL_FILES: usize = 10_000;

/// One row of the version list (S-17.17), in its order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the fields are the route's JSON fields (S-17.17)"
)]
#[schemars(rename = "ModelVersion")]
pub(crate) struct Row {
    file: String,
    quant: String,
    size_bytes: u64,
    download_bytes: u64,
    downloaded: bool,
    partly_downloaded: bool,
    remaining_bytes: Option<u64>,
    unfinished_transport: Option<&'static str>,
    resumable: bool,
    has_update: bool,
    missing_helper_file: Option<String>,
    missing_helper_bytes: u64,
}

/// The version list (S-17.17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "ModelVersions")]
pub(crate) struct VersionList {
    repo: String,
    versions: Vec<Row>,
    vision: bool,
    default_version: Option<String>,
    from_disk: bool,
}

/// The file list of `repo` within the safety net, or why it is not (for
/// S-17.17's `Could not list the versions of <repo>: <reason>`).
pub(super) fn within_bounds(repo: &str, files: &[RepoFile]) -> Result<(), String> {
    let model_files = files
        .iter()
        .filter(|file| is_model_file(&file.path))
        .count();
    if model_files > MAX_MODEL_FILES {
        Err(format!(
            "the file list of {repo} has {model_files} GGUF model files, more than the {MAX_MODEL_FILES} the Gateway reads"
        ))
    } else {
        Ok(())
    }
}

/// The versions in `files`, in listing order: each label (letter case
/// ignored) once, named by its first file's label, with its files
/// (S-17.16).
pub(crate) fn grouped(files: &[RepoFile]) -> Vec<(String, Vec<RepoFile>)> {
    let models: Vec<(&RepoFile, String)> = files
        .iter()
        .filter(|file| is_model_file(&file.path))
        .map(|file| (file, file.path.to_ascii_lowercase()))
        .collect();
    let by_path: HashMap<&str, &RepoFile> = files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .rev()
        .collect();
    let mut seen = HashSet::new();
    let mut versions = Vec::new();
    for (file, _) in &models {
        let label = file_label(&file.path);
        if !valid_version(&label) || !seen.insert(label.to_lowercase()) {
            continue;
        }
        let lower = label.to_ascii_lowercase();
        let candidates: Vec<&RepoFile> = models
            .iter()
            .filter(|(_, path)| holds_lower_quant(path, &lower))
            .map(|(file, _)| *file)
            .collect();
        if let Some(Ok(picked)) = pick_among(&candidates, |path| by_path.get(path).copied()) {
            versions.push((label, picked));
        }
    }
    versions
}

/// The repo `repo`'s version list from its file list `files` and the
/// copies in its folder of the models folder.
pub(crate) fn versions(repo: &str, files: &[RepoFile], copies: &Copies) -> VersionList {
    let grouped = grouped(files);
    let projectors: Vec<&RepoFile> = files
        .iter()
        .filter(|file| is_projector(&file.path))
        .collect();
    let chosen = projector(files);
    let top: Vec<&(String, Vec<RepoFile>)> = grouped
        .iter()
        .filter(|(_, files)| files.first().is_some_and(|file| !file.path.contains('/')))
        .collect();
    let candidates: Vec<&str> = if top.is_empty() {
        grouped.iter().map(|(label, _)| label.as_str()).collect()
    } else {
        top.iter().map(|(label, _)| label.as_str()).collect()
    };
    let default_version = preferred(&candidates).map(|at| candidates[at].to_owned());
    let mut rows: Vec<Row> = grouped
        .iter()
        .map(|(label, version)| {
            row(
                copies,
                Version {
                    label,
                    files: version,
                    projectors: &projectors,
                    chosen,
                },
            )
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.size_bytes));
    VersionList {
        repo: repo.to_owned(),
        versions: rows,
        vision: !projectors.is_empty(),
        default_version,
        from_disk: false,
    }
}

/// One version and the repo's projectors.
#[derive(Debug, Clone, Copy)]
struct Version<'a> {
    label: &'a str,
    files: &'a [RepoFile],
    projectors: &'a [&'a RepoFile],
    chosen: Option<&'a RepoFile>,
}

/// The length of `file`'s unfinished `.part` file in the models folder.
fn part_length(repo_dir: &Path, file: &RepoFile) -> Option<u64> {
    fs::metadata(part_path(&inside(repo_dir, &file.path)))
        .ok()
        .filter(fs::Metadata::is_file)
        .map(|meta| meta.len())
}

/// Whether `file` has an unfinished `.xet.part` file in the models folder.
fn has_xet_part(repo_dir: &Path, file: &RepoFile) -> bool {
    let mut name = inside(repo_dir, &file.path).into_os_string();
    name.push(".xet.part");
    Path::new(&name).is_file()
}

/// Whether the copy at `file`'s path is that file as listed (S-17.21): its
/// identity is the listed SHA-256, or it is known only by its size and has
/// the listed size.
fn up_to_date(copies: &Copies, file: &RepoFile, listed: &str) -> bool {
    let Some(size) = copies.size(&file.path) else {
        return false;
    };
    match copies.identity(&file.path, size) {
        Some(known) => known.eq_ignore_ascii_case(listed),
        None => size == file.size,
    }
}

/// The row of `version` (S-17.17, S-17.19 to S-17.21).
fn row(copies: &Copies, version: Version<'_>) -> Row {
    let repo_dir = copies.repo_dir();
    let files = version.files;
    let size_bytes: u64 = files.iter().map(|file| file.size).sum();
    let chosen_size = version.chosen.map_or(0, |file| file.size);
    let any_projector_counted = version.projectors.iter().any(|file| copies.counted(file));
    // S-17.19: a projector "on the computer", whatever its size.
    let any_projector_present = version
        .projectors
        .iter()
        .any(|file| copies.size(&file.path).is_some());
    let all_counted = files.iter().all(|file| copies.counted(file))
        && (version.projectors.is_empty() || any_projector_counted);
    let present: Option<Vec<u64>> = files.iter().map(|file| copies.size(&file.path)).collect();
    let near_enough = present.is_some_and(|sizes| {
        u128::from(sizes.iter().sum::<u64>()) * 100 >= u128::from(size_bytes) * 99
    }) && (version.projectors.is_empty() || any_projector_present);
    let mark = marked(repo_dir, version.label);
    let downloaded = !mark && (all_counted || near_enough);
    let part = files
        .iter()
        .any(|file| part_length(repo_dir, file).is_some());
    let xet = files.iter().any(|file| has_xet_part(repo_dir, file));
    let partly =
        !downloaded && (files.iter().any(|file| copies.counted(file)) || part || xet || mark);
    let left = |file: &RepoFile| {
        if copies.counted(file) {
            0
        } else {
            file.size
                .saturating_sub(part_length(repo_dir, file).unwrap_or(0))
        }
    };
    let remaining_bytes = partly.then(|| {
        let projector = match version.chosen {
            Some(_) if any_projector_present => 0,
            Some(file) => left(file),
            None => 0,
        };
        files.iter().map(left).sum::<u64>() + projector
    });
    let unfinished_transport = match (partly, part, xet) {
        (true, true, _) => Some("http"),
        (true, false, true) => Some("xet"),
        _ => None,
    };
    let has_update = downloaded
        && files.iter().chain(version.chosen).any(|file| {
            file.sha256
                .as_deref()
                .is_some_and(|listed| !up_to_date(copies, file, listed))
        });
    Row {
        file: files
            .first()
            .map_or_else(String::new, |file| file.path.clone()),
        quant: version.label.to_owned(),
        size_bytes,
        download_bytes: size_bytes + chosen_size,
        downloaded,
        partly_downloaded: partly,
        remaining_bytes,
        unfinished_transport,
        resumable: unfinished_transport == Some("http"),
        has_update,
        missing_helper_file: None,
        missing_helper_bytes: 0,
    }
}

#[cfg(test)]
#[path = "versions-tests.rs"]
mod tests;
