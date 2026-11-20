//! The download mark (S-18.29): `.runvil-<QUANT>.cancelled` in the repo's
//! folder, JSON `{"format": 1, "repo", "quant", "transport",
//! "cancelled_at"}` (`cancelled_at` in seconds since 1970), written through
//! a new file and a rename ([`super::record::save`]) when a download ends
//! cancelled, so the version still reads as unfinished after a restart.
//! A failure to write it is only logged.
//!
//! Its transport is `http` when a `.part` file of the version's own files
//! is in the folder, else `xet` when a `.xet.part` one is, else the one the
//! rules of S-18.9 would pick now: plain HTTP, the only way the MVP fetches
//! files (Xet is on the later list, PLAN-MVP2.md section 5).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use super::fetch::part_path;
use super::list::RepoFile;
use super::record::{inside, save};

/// The mark as written.
#[derive(Debug, Serialize)]
struct Mark<'a> {
    format: u32,
    repo: &'a str,
    quant: &'a str,
    transport: &'static str,
    cancelled_at: u64,
}

/// `.runvil-<quant>.cancelled` in `repo_dir`.
pub(crate) fn mark_path(repo_dir: &Path, quant: &str) -> PathBuf {
    repo_dir.join(format!(".runvil-{quant}.cancelled"))
}

/// The transport of an unfinished download of the version `files` in
/// `repo_dir` (S-18.29).
pub(crate) fn transport(repo_dir: &Path, files: &[RepoFile]) -> &'static str {
    let has = |end: &str| {
        files.iter().any(|file| {
            let mut name = inside(repo_dir, &file.path).into_os_string();
            name.push(end);
            Path::new(&name).is_file()
        })
    };
    let plain = files
        .iter()
        .any(|file| part_path(&inside(repo_dir, &file.path)).is_file());
    if plain || !has(".xet.part") {
        "http"
    } else {
        "xet"
    }
}

/// Writes the mark of `repo`'s version `quant`, whose own files are
/// `files` (empty when not known yet), in `repo_dir`, making the folder; a
/// failure is only logged.
pub(crate) fn write(repo_dir: &Path, repo: &str, quant: &str, files: &[RepoFile]) {
    let mark = Mark {
        format: 1,
        repo,
        quant,
        transport: transport(repo_dir, files),
        cancelled_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    };
    let path = mark_path(repo_dir, quant);
    let written = serde_json::to_vec(&mark)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            fs::create_dir_all(repo_dir).map_err(|error| error.to_string())?;
            save(&path, &bytes).map_err(|error| error.to_string())
        });
    if let Err(error) = written {
        tracing::warn!("cannot write the download mark {}: {error}", path.display());
    }
}

/// Removes every mark of the version `quant` in `repo_dir`, its name in
/// any letter case (S-18.29); a failure is only logged.
pub(crate) fn remove(repo_dir: &Path, quant: &str) {
    let wanted = format!(".runvil-{quant}.cancelled").to_ascii_lowercase();
    let Ok(entries) = fs::read_dir(repo_dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().to_ascii_lowercase() == wanted
            && let Err(error) = fs::remove_file(entry.path())
        {
            tracing::warn!(
                "cannot remove the download mark {}: {error}",
                entry.path().display()
            );
        }
    }
}

#[cfg(test)]
#[path = "mark-tests.rs"]
mod tests;
