//! S-19.18: the scan folders' report in `GET /admin/config`, under
//! `settings["local.scan_dirs"].folders`: one row per scan folder in effect
//! (`[local] scan_dirs` first, then `--scan-dir`), with the folder as
//! written, its `subfolders` switch, where it comes from, its status worked
//! out now ([`super::scan_status`]) and the names of the scan-folder models
//! whose file is inside it (an Ollama tag by its blob), named as the library
//! names them: a location as its location code for a caller with the key
//! (S-3.9, S-3.11).
//!
//! A hanging drive never holds the report up (S-19.41): the walks run on
//! threads of their own, all started at once, each waited for at most the
//! library's limit per folder ([`super::scan_looks::FOLDER_WAIT`], 5
//! seconds) and never past [`WALK_WAIT`] in all; a folder not looked at by
//! then reads `slow`, and the report is answered anyway. A folder whose
//! last library look was given up reads `slow` too, with the models its
//! last finished look found, and is not walked. At most one walk of a folder
//! runs at a time: while one from an earlier report still runs, the folder
//! reads `slow` at once and no other walk of it starts, so stuck walks never
//! pile up.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::Serialize;

use super::scan::{FolderSource, ScanDir};
use super::scan_status::{Status, status};
use crate::library::Library;
use crate::library::known::{Known, normalised};
use crate::settings::protected::is_at_or_inside;

/// How long a report waits for its folders' walks, in all.
pub(crate) const WALK_WAIT: Duration = Duration::from_secs(10);

/// One scan folder in the report (S-19.18).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[schemars(rename = "ScanFolder")]
pub(crate) struct Folder {
    /// The folder as written (without surrounding spaces).
    pub(crate) path: String,
    /// Whether every folder below it is searched too.
    pub(crate) subfolders: bool,
    /// `file` for `[local] scan_dirs`, `command_line` for `--scan-dir`.
    pub(crate) source: FolderSource,
    /// Its status, worked out now; `slow` when it was not looked at in time.
    pub(crate) status: Status,
    /// The names of the scan-folder models whose file is inside it, as the
    /// library names them (location codes for a caller with the key).
    pub(crate) models: Vec<String>,
}

/// What works a folder's status out: the folder, and whether models were
/// found in it.
pub(crate) type Walk = Arc<dyn Fn(&Path, bool) -> Status + Send + Sync>;

/// The folders whose walk runs now, written one way.
#[derive(Debug, Default)]
pub(crate) struct Walks {
    /// The folders, written one way.
    running: Arc<Mutex<HashSet<String>>>,
}

/// A folder's walk running; the folder is free again once it is dropped.
struct Claim {
    /// The folders whose walk runs.
    running: Arc<Mutex<HashSet<String>>>,
    /// This folder, written one way.
    folder: String,
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.folder);
    }
}

impl Walks {
    /// The right to walk `folder`, unless a walk of it runs already.
    fn claim(&self, folder: &Path) -> Option<Claim> {
        let folder = normalised(folder);
        let fresh = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(folder.clone());
        fresh.then(|| Claim {
            running: Arc::clone(&self.running),
            folder,
        })
    }
}

/// The names of the scan-folder models of `listed` whose file (an Ollama
/// tag's blob) is inside `dir`, in the library's order. Without
/// `subfolders` a file below the folder counts only when the folder's own
/// look found it (its caches, records, LM Studio's and Ollama's layouts,
/// S-19.17) or it lies directly in the folder, never because a look of
/// another scan folder found it there.
fn models_in<'a>(dir: &ScanDir, listed: &'a [Known]) -> Vec<&'a str> {
    let folder = normalised(&dir.path);
    listed
        .iter()
        .filter(|known| known.added_by == "scan_folder")
        .filter(|known| {
            let Some(file) = known.files.as_ref().and_then(|files| files.first()) else {
                return false;
            };
            let own = known
                .scan_folder
                .as_deref()
                .is_some_and(|found_by| normalised(found_by) == folder);
            let directly = file
                .parent()
                .is_some_and(|parent| normalised(parent) == folder);
            is_at_or_inside(file, &dir.path) && (dir.subfolders || own || directly)
        })
        .map(|known| known.name.as_str())
        .collect()
}

/// How a folder's status is found in one report.
enum Look {
    /// By its own walk, running now.
    Walk(tokio::task::JoinHandle<Status>),
    /// As an earlier row's: the same folder, listed again.
    Same(usize),
    /// Not at all: the library's last look of it was given up, or a walk
    /// of it from an earlier report still runs. It reads `slow`.
    Slow,
}

impl Library {
    /// The scan folders' report (S-19.18); `paths` says whether the caller
    /// may see paths (the sign-in cookie may, the key may not, S-3.9).
    pub(crate) async fn scan_folders(self: Arc<Self>, paths: bool) -> Vec<Folder> {
        self.scan_folders_with(paths, WALK_WAIT, Arc::new(status))
            .await
    }

    /// [`Self::scan_folders`], each folder's status worked out by `walk`,
    /// each walk waited for at most the library's limit per folder, and
    /// never past `limit` in all.
    pub(crate) async fn scan_folders_with(
        self: Arc<Self>,
        paths: bool,
        limit: Duration,
        walk: Walk,
    ) -> Vec<Folder> {
        let dirs = self.scan_dirs().to_vec();
        if dirs.is_empty() {
            return Vec::new();
        }
        let listed = match self.current(Instant::now() + self.wait).await {
            Ok(listed) => listed,
            Err(reason) => {
                tracing::warn!("the scan folders' models could not be listed: {reason}");
                Vec::new()
            }
        };
        let looks = Arc::clone(&self.sources.looks);
        let deadline = tokio::time::Instant::now() + limit.min(looks.limit());
        // Every walk starts first; then all are waited for by one deadline.
        // A folder listed twice (written one way) is walked once.
        let mut first: HashMap<String, usize> = HashMap::new();
        let started: Vec<_> = dirs
            .into_iter()
            .enumerate()
            .map(|(index, dir)| {
                let models: Vec<String> = models_in(&dir, &listed)
                    .into_iter()
                    .map(|name| self.shown(name, paths))
                    .collect();
                let has_models = !models.is_empty();
                let look = match first.entry(normalised(&dir.path)) {
                    Entry::Occupied(earlier) => Look::Same(*earlier.get()),
                    Entry::Vacant(place) => {
                        place.insert(index);
                        let claim = (!looks.slow(&dir.path))
                            .then(|| self.walks.claim(&dir.path))
                            .flatten();
                        claim.map_or(Look::Slow, |claim| {
                            let walk = Arc::clone(&walk);
                            let folder = dir.path.clone();
                            Look::Walk(tokio::task::spawn_blocking(move || {
                                let _claim = claim;
                                walk(&folder, has_models)
                            }))
                        })
                    }
                };
                (dir, models, look)
            })
            .collect();
        let mut slow = 0usize;
        let mut report: Vec<Folder> = Vec::with_capacity(started.len());
        for (dir, models, look) in started {
            let status = match look {
                Look::Slow => Status::Slow,
                Look::Same(earlier) => report.get(earlier).map_or(Status::Slow, |row| row.status),
                Look::Walk(walking) => match tokio::time::timeout_at(deadline, walking).await {
                    Ok(Ok(status)) => status,
                    Ok(Err(error)) => {
                        tracing::warn!("a scan folder's walk stopped: {error}");
                        Status::Unreadable
                    }
                    Err(_) => Status::Slow,
                },
            };
            if status == Status::Slow {
                slow += 1;
            }
            report.push(Folder {
                path: dir.written,
                subfolders: dir.subfolders,
                source: dir.source,
                status,
                models,
            });
        }
        if slow > 0 {
            tracing::warn!(
                "{slow} scan folder(s) could not be looked at in time and are reported as slow"
            );
        }
        report
    }
}

#[cfg(test)]
#[path = "scan_report-tests.rs"]
mod tests;
