//! The download record (S-18.6) and which listed files already have a
//! counted copy in the models folder (S-17.18).
//!
//! Once every file of a version is on the computer, the Gateway writes
//! `<models>/<org>/<repo>/.runvil-<QUANT>.json` as indented JSON: `{"model":
//! [{"path", "size", "sha256"}, ...], "mmproj": null, "helpers": []}`. A
//! failure to write it is ignored. A listed file has a counted copy when a
//! file of exactly its listed size is at `<models>/<org>/<repo>/<path>` and
//! is not known to be another version: when the list gives a SHA-256 and the
//! newest record (by its file's modification time) that names that path at
//! that size gives a different one, it does not count. The MVP never looks
//! in the Hugging Face cache (PLAN.md, the owner's decision 1; S-17.18's
//! cache part is stage 2).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::list::RepoFile;

/// One file in a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RecordFile {
    /// Its path in the repo.
    pub(crate) path: String,
    /// Its size in bytes.
    pub(crate) size: u64,
    /// The listed SHA-256, or null.
    pub(crate) sha256: Option<String>,
}

/// A version's download record (S-18.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Record {
    /// The model files.
    pub(crate) model: Vec<RecordFile>,
    /// The projector; always null in the MVP.
    pub(crate) mmproj: Option<RecordFile>,
    /// The helper files; always empty in the MVP.
    pub(crate) helpers: Vec<RecordFile>,
}

/// `.runvil-<quant>.json` in `repo_dir`.
pub(crate) fn record_path(repo_dir: &Path, quant: &str) -> PathBuf {
    repo_dir.join(format!(".runvil-{quant}.json"))
}

/// Writes the record of `files` for `quant` in `repo_dir`, making the
/// folder; a failure is only logged (S-18.6).
pub(crate) fn write(repo_dir: &Path, quant: &str, files: &[RepoFile]) {
    let record = Record {
        model: files
            .iter()
            .map(|file| RecordFile {
                path: file.path.clone(),
                size: file.size,
                sha256: file.sha256.clone(),
            })
            .collect(),
        mmproj: None,
        helpers: Vec::new(),
    };
    let path = record_path(repo_dir, quant);
    let written = serde_json::to_vec_pretty(&record)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            fs::create_dir_all(repo_dir).map_err(|error| error.to_string())?;
            fs::write(&path, bytes).map_err(|error| error.to_string())
        });
    if let Err(error) = written {
        tracing::debug!(
            "cannot write the download record {}: {error}",
            path.display()
        );
    }
}

/// Every record in `repo_dir`, newest first by modification time.
fn records(repo_dir: &Path) -> Vec<Record> {
    let Ok(entries) = fs::read_dir(repo_dir) else {
        return Vec::new();
    };
    let mut found: Vec<(SystemTime, Record)> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with(".runvil-")
                && Path::new(&name)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        })
        .filter_map(|entry| {
            let modified = entry.metadata().and_then(|meta| meta.modified()).ok()?;
            let record = serde_json::from_slice(&fs::read(entry.path()).ok()?).ok()?;
            Some((modified, record))
        })
        .collect();
    found.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    found.into_iter().map(|(_, record)| record).collect()
}

/// `path` (with `/`) inside `folder`.
pub(crate) fn inside(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(folder.to_path_buf(), |place, part| place.join(part))
}

/// Whether `file` has a counted copy in `repo_dir` (S-17.18, models folder
/// only).
pub(crate) fn has_counted_copy(repo_dir: &Path, file: &RepoFile) -> bool {
    let copy = inside(repo_dir, &file.path);
    let right_size =
        fs::metadata(&copy).is_ok_and(|meta| meta.is_file() && meta.len() == file.size);
    if !right_size {
        return false;
    }
    let Some(listed) = &file.sha256 else {
        return true;
    };
    let identity = records(repo_dir).into_iter().find_map(|record| {
        record
            .model
            .into_iter()
            .chain(record.mmproj)
            .chain(record.helpers)
            .find(|known| known.path == file.path && known.size == file.size)
            .map(|known| known.sha256)
    });
    match identity {
        Some(Some(known)) => known.eq_ignore_ascii_case(listed),
        _ => true,
    }
}
