//! The versions the Gateway downloaded into its models folder (S-19.7):
//! each download record `<models>/<org>/<repo>/.runvil-<QUANT>.json`
//! (S-18.6) whose files all have a copy there is a model named
//! `<org>/<repo>:<QUANT>`, with the projector the record lists. A version
//! with a download mark (`.runvil-<QUANT>.cancelled`, any letter case,
//! S-18.29) is not listed.
//!
//! A version a `[[local_model]]` entry names by its `source` is looked up
//! the same way, and, when it has no record, by S-17.16's rules on the
//! `.gguf` files in its repo's folder, as the download picks them.
//!
//! The folders are only read, and only so far: at most [`ENTRIES`]
//! entries of each folder, and [`DEPTH`] folders down inside a repo's
//! folder. Everything outside the models folder is never read.

use std::fs;
use std::path::{Path, PathBuf};

use crate::download::list::RepoFile;
use crate::download::pick;
use crate::download::record::{Record, RecordFile, inside};

/// The most entries of one folder looked at.
const ENTRIES: usize = 2_000;

/// How deep inside a repo's folder `.gguf` files are looked for.
const DEPTH: usize = 4;

/// A version with every file on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Version {
    /// The repo's owner.
    pub(crate) org: String,
    /// The repo's name.
    pub(crate) repo: String,
    /// The quant, as the record's file name spells it.
    pub(crate) quant: String,
    /// The model files, first file first.
    pub(crate) files: Vec<PathBuf>,
    /// The projector, when the record lists one (S-9.16: a vision model).
    pub(crate) projector: Option<PathBuf>,
    /// Every file's size added up, the projector's included.
    pub(crate) size: u64,
}

impl Version {
    /// `org/repo:QUANT`.
    pub(crate) fn name(&self) -> String {
        format!("{}/{}:{}", self.org, self.repo, self.quant)
    }

    /// The model files, then the projector.
    pub(crate) fn all_files(&self) -> Vec<PathBuf> {
        self.files
            .iter()
            .chain(self.projector.as_ref())
            .cloned()
            .collect()
    }
}

/// The first [`ENTRIES`] names of a folder's entries, in name order.
fn entries(folder: &Path) -> Vec<String> {
    let Ok(read) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_unstable();
    names.truncate(ENTRIES);
    names
}

/// Whether `name` is a valid part of a repo's name.
fn valid_part(name: &str) -> bool {
    pick::parse_source(&format!("{name}/{name}:Q")).is_ok()
}

/// Whether `path`, a file's path in a repo, is safe to look for inside the
/// repo's folder: parts that are not empty, `.` or `..`, and no `\` or
/// `:`.
fn safe_path(path: &str) -> bool {
    path.split('/')
        .all(|part| !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':']))
}

/// The copy of `file` in `repo_dir`, when it is there at its listed size.
fn copy(repo_dir: &Path, file: &RecordFile) -> Option<PathBuf> {
    if !safe_path(&file.path) {
        return None;
    }
    let place = inside(repo_dir, &file.path);
    fs::metadata(&place)
        .is_ok_and(|meta| meta.is_file() && meta.len() == file.size)
        .then_some(place)
}

/// The record of `quant` in `repo_dir` (its name in any letter case), with
/// the quant as its file name spells it.
fn record(repo_dir: &Path, quant: &str) -> Option<(String, Record)> {
    let wanted = format!(".runvil-{quant}.json").to_ascii_lowercase();
    let name = entries(repo_dir)
        .into_iter()
        .find(|name| name.to_ascii_lowercase() == wanted)?;
    let spelled = name
        .get(".runvil-".len()..name.len() - ".json".len())?
        .to_owned();
    let bytes = read_small(&repo_dir.join(&name))?;
    Some((spelled, serde_json::from_slice(&bytes).ok()?))
}

/// The record of `org/repo:quant` in `models_dir` as it is named on disk
/// (any letter case), when there is one.
pub(crate) fn record_file(
    models_dir: &Path,
    org: &str,
    repo: &str,
    quant: &str,
) -> Option<PathBuf> {
    if !valid_part(org) || !valid_part(repo) {
        return None;
    }
    let repo_dir = models_dir.join(org).join(repo);
    let wanted = format!(".runvil-{quant}.json").to_ascii_lowercase();
    entries(&repo_dir)
        .into_iter()
        .find(|name| name.to_ascii_lowercase() == wanted)
        .map(|name| repo_dir.join(name))
}

/// The file at `path` when it is at most 1 MiB, as records are.
fn read_small(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::metadata(path).ok()?;
    (meta.is_file() && meta.len() <= 1024 * 1024)
        .then(|| fs::read(path).ok())
        .flatten()
}

/// Whether `quant` of `repo_dir` has a download mark.
pub(crate) fn marked(repo_dir: &Path, quant: &str) -> bool {
    let mark = format!(".runvil-{quant}.cancelled").to_ascii_lowercase();
    entries(repo_dir)
        .iter()
        .any(|name| name.to_ascii_lowercase() == mark)
}

/// The version `org/repo:quant` in `models_dir` by its record, when every
/// file has a copy and it has no download mark.
fn by_record(models_dir: &Path, org: &str, repo: &str, quant: &str) -> Option<Version> {
    let repo_dir = models_dir.join(org).join(repo);
    let (spelled, record) = record(&repo_dir, quant)?;
    if record.model.is_empty() || marked(&repo_dir, quant) {
        return None;
    }
    let files: Vec<PathBuf> = record
        .model
        .iter()
        .map(|file| copy(&repo_dir, file))
        .collect::<Option<_>>()?;
    let projector = match &record.mmproj {
        Some(file) => Some(copy(&repo_dir, file)?),
        None => None,
    };
    let size = record
        .model
        .iter()
        .chain(&record.mmproj)
        .map(|file| file.size)
        .fold(0u64, u64::saturating_add);
    Some(Version {
        org: org.to_owned(),
        repo: repo.to_owned(),
        quant: spelled,
        files,
        projector,
        size,
    })
}

/// The `.gguf` files under `folder`, as repo paths below `prefix`.
fn gguf_files(folder: &Path, prefix: &str, depth: usize, found: &mut Vec<RepoFile>) {
    for name in entries(folder) {
        let place = folder.join(&name);
        let path = format!("{prefix}{name}");
        let Ok(meta) = fs::symlink_metadata(&place) else {
            continue;
        };
        if meta.is_dir() && depth < DEPTH {
            gguf_files(&place, &format!("{path}/"), depth + 1, found);
        } else if meta.is_file() && pick::is_model_file(&path) {
            found.push(RepoFile {
                path,
                size: meta.len(),
                sha256: None,
            });
        }
    }
}

/// The version `org/repo:quant` in `models_dir`: by its record, else, with
/// no record, by S-17.16's rules on the repo folder's `.gguf` files.
pub(crate) fn version(models_dir: &Path, org: &str, repo: &str, quant: &str) -> Option<Version> {
    if !valid_part(org) || !valid_part(repo) {
        return None;
    }
    let repo_dir = models_dir.join(org).join(repo);
    if record(&repo_dir, quant).is_some() {
        return by_record(models_dir, org, repo, quant);
    }
    if marked(&repo_dir, quant) {
        return None;
    }
    let mut listed = Vec::new();
    gguf_files(&repo_dir, "", 0, &mut listed);
    let picked = pick::version_files(&listed, quant).ok()?;
    Some(Version {
        org: org.to_owned(),
        repo: repo.to_owned(),
        quant: quant.to_owned(),
        files: picked
            .iter()
            .map(|file| inside(&repo_dir, &file.path))
            .collect(),
        projector: None,
        size: picked
            .iter()
            .map(|file| file.size)
            .fold(0u64, u64::saturating_add),
    })
}

/// Every version downloaded into `models_dir` that has a record, in name
/// order of owner, repo and record.
pub(crate) fn downloads(models_dir: &Path) -> Vec<Version> {
    let mut found = Vec::new();
    for org in entries(models_dir)
        .into_iter()
        .filter(|name| valid_part(name))
    {
        let org_dir = models_dir.join(&org);
        for repo in entries(&org_dir)
            .into_iter()
            .filter(|name| valid_part(name))
        {
            let repo_dir = org_dir.join(&repo);
            for name in entries(&repo_dir) {
                let quant = name
                    .strip_prefix(".runvil-")
                    .and_then(|rest| rest.strip_suffix(".json"))
                    .filter(|quant| valid_part(quant));
                if let Some(quant) = quant
                    && let Some(version) = by_record(models_dir, &org, &repo, quant)
                {
                    found.push(version);
                }
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "found-tests.rs"]
pub(crate) mod tests;
