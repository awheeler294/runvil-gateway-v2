//! The scan folders in effect (S-19.15), replaced at an apply (S-2.9): the
//! `[local] scan_dirs` folders, then each `--scan-dir` folder of this run
//! not already among them (S-1.5). The `--scan-dir` folders are kept for
//! the whole run, also one the file named too, so it stays when an apply
//! drops it from the file.
//!
//! After an apply that changes them, the library looks at the disk at once
//! ([`Library::follow_scan_change`]): a new folder's models are found, and
//! a removed folder's models leave the lists, each unloaded once it answers
//! nothing (S-19.2): until then it stays, and the library looks again each
//! time the models' requests change, until none is left waiting. No file in
//! any folder is ever touched.

use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};

use super::Sources;
use super::scan::{FolderSource, ScanDir};
use crate::library::Library;

/// The scan folders in effect.
#[derive(Debug, Default)]
pub(crate) struct InEffect(RwLock<Lists>);

/// The scan folders, by where they come from, and all of them in order.
#[derive(Debug, Default)]
struct Lists {
    /// `[local] scan_dirs`, as the settings in effect give them.
    file: Vec<ScanDir>,
    /// The `--scan-dir` folders accepted at start-up.
    command_line: Vec<ScanDir>,
    /// The file's, then each `--scan-dir` one not already among them.
    all: Arc<Vec<ScanDir>>,
}

/// `file`, then each folder of `command_line` not already listed.
fn merged(file: &[ScanDir], command_line: &[ScanDir]) -> Vec<ScanDir> {
    let mut all = file.to_vec();
    for dir in command_line {
        if !all.iter().any(|listed| listed.is(&dir.path)) {
            all.push(dir.clone());
        }
    }
    all
}

impl InEffect {
    /// The scan folders `dirs` at start-up: the file's and the
    /// `--scan-dir` ones, told apart by their source.
    pub(crate) fn new(dirs: Vec<ScanDir>) -> Self {
        let (command_line, file): (Vec<ScanDir>, Vec<ScanDir>) = dirs
            .into_iter()
            .partition(|dir| dir.source == FolderSource::CommandLine);
        let all = Arc::new(merged(&file, &command_line));
        Self(RwLock::new(Lists {
            file,
            command_line,
            all,
        }))
    }

    /// Every scan folder in effect, in order.
    pub(crate) fn all(&self) -> Arc<Vec<ScanDir>> {
        Arc::clone(&self.0.read().unwrap_or_else(PoisonError::into_inner).all)
    }

    /// Takes `file` as the `[local] scan_dirs` folders; whether they
    /// changed.
    fn set_file(&self, file: Vec<ScanDir>) -> bool {
        let mut lists = self.0.write().unwrap_or_else(PoisonError::into_inner);
        if lists.file == file {
            return false;
        }
        lists.all = Arc::new(merged(&file, &lists.command_line));
        lists.file = file;
        true
    }
}

/// The `[local] scan_dirs` folders written `texts`, each with its
/// `subfolders` switch in `switches`, placed at `placed` (S-19.15).
pub(crate) fn in_file(texts: &[String], switches: &[bool], placed: &[PathBuf]) -> Vec<ScanDir> {
    texts
        .iter()
        .zip(placed)
        .enumerate()
        .map(|(index, (text, path))| ScanDir {
            path: path.clone(),
            subfolders: switches.get(index).copied().unwrap_or(false),
            written: text.clone(),
            source: FolderSource::File,
        })
        .collect()
}

impl Library {
    /// Takes the `[local] scan_dirs` folders `file` into effect at an apply
    /// (S-19.15, S-2.9), the `--scan-dir` ones kept after them; whether
    /// the folders changed.
    pub(crate) fn set_file_scan_dirs(&self, file: Vec<ScanDir>) -> bool {
        self.scan.set_file(file)
    }

    /// Where models are looked for, with the scan folders in effect now.
    pub(crate) fn sources(&self) -> Sources {
        Sources {
            scan: self.scan.all().to_vec(),
            ..self.sources.clone()
        }
    }

    /// After an apply that changed the scan folders: brings the models
    /// found on disk up to date at once, then again each time the models'
    /// requests change while a model no longer found still answers (S-19.2),
    /// until none is left, or the Gateway stops.
    pub(crate) async fn follow_scan_change(self: Arc<Self>) {
        let mut changes = self.models.changes();
        loop {
            changes.borrow_and_update();
            if self.models.is_stopping() {
                return;
            }
            let library = Arc::clone(&self);
            let waiting = tokio::task::spawn_blocking(move || {
                library.update_now();
                library.disk.lingering()
            })
            .await;
            if !matches!(waiting, Ok(true)) {
                return;
            }
            if changes.changed().await.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
#[path = "scan_live-tests.rs"]
mod tests;
