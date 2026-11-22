//! Emptying one folder for Clear (S-19.38), or counting what that would
//! remove (S-19.34). Split from `clear.rs` to keep each file under 500
//! lines.
//!
//! The folder is walked from its resolved path, never following a link or
//! junction: each entry is first asked of the [`Keeper`], another app's
//! private or link folder is never entered nor deleted, and every deletion
//! goes through `remove/erase.rs`, which opens the entry as itself, checks
//! where its handle really is (inside the folder, not kept) and deletes
//! through that same handle: a link or junction as the link itself, a
//! folder only once it is empty. Folders are walked at most 64 down;
//! anything deeper stays. A file with several names (hard links) frees its
//! bytes once every one of its names is gone.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::keep::{Keeper, Why};
use super::measure::DEPTH;
use crate::library::remove::erase::{
    Gone, Refused, compared, delete_entry_inside, measure_entry_inside, plain,
};
use crate::settings::protected::other_apps_folder;

/// What clearing one folder did, or would do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Report {
    /// The bytes freed.
    pub(crate) freed: u64,
    /// The entries directly in the folder removed entirely.
    pub(crate) removed: u64,
    /// Each entry kept because it is in use, and each that could not be
    /// deleted.
    pub(crate) errors: Vec<String>,
}

impl Report {
    /// `other` added to this one.
    pub(crate) fn add(&mut self, other: Self) {
        self.freed = self.freed.saturating_add(other.freed);
        self.removed = self.removed.saturating_add(other.removed);
        self.errors.extend(other.errors);
    }

    /// A report of `error` alone.
    pub(crate) fn refused(error: String) -> Self {
        Self {
            errors: vec![error],
            ..Self::default()
        }
    }
}

/// The bytes of files with several names, counted once all their names
/// went: by identity, how many went.
#[derive(Debug, Default)]
struct Shared(HashMap<(u64, u64), u64>);

impl Shared {
    /// What `gone` frees, counting a file with several names once its last
    /// name inside went.
    fn frees(&mut self, gone: Gone) -> u64 {
        let Some((id, names, size)) = gone.shared else {
            return gone.frees;
        };
        let seen = self.0.entry(id).or_insert(0);
        *seen += 1;
        if *seen == names { size } else { 0 }
    }
}

/// Empties the resolved `folder` but what `keeper` keeps (`delete`), or
/// only counts what that would remove, stopping at `deadline` when given
/// (what was counted so far then stands).
pub(crate) fn empty(
    folder: &Path,
    keeper: &Keeper,
    delete: bool,
    deadline: Option<Instant>,
) -> Report {
    let keep = |real: &Path| keeper.why(real).is_some();
    let erase = |path: &Path| {
        if delete {
            delete_entry_inside(folder, &keep, path)
        } else {
            measure_entry_inside(folder, &keep, path)
        }
    };
    let mut report = Report::default();
    let fail = |report: &mut Report, message: String| {
        tracing::warn!("clearing {}: {message}", plain(folder));
        report.errors.push(message);
    };
    let mut shared = Shared::default();
    // The folders below, in the order found (a folder before those in it),
    // and those that keep something, so stay.
    let mut folders: Vec<(PathBuf, usize)> = Vec::new();
    let mut staying: HashSet<String> = HashSet::new();
    let mut pending = vec![(folder.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = pending.pop() {
        let read = match fs::read_dir(&dir) {
            Ok(read) => read,
            Err(error) => {
                fail(
                    &mut report,
                    format!("could not delete {}: {error}", plain(&dir)),
                );
                staying.insert(compared(&dir));
                continue;
            }
        };
        for entry in read.flatten() {
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                tracing::warn!(
                    "counting what clearing {} would remove stopped at its time limit",
                    plain(folder)
                );
                return report;
            }
            let path = entry.path();
            // Another app's private or link folder: never entered, never
            // deleted (S-2.19, R-56).
            if other_apps_folder(&path) {
                staying.insert(compared(&dir));
                continue;
            }
            match keeper.why(&path) {
                Some(Why::InUse) => {
                    fail(&mut report, format!("{} is in use", plain(&path)));
                    staying.insert(compared(&dir));
                    continue;
                }
                Some(Why::Kept) => {
                    staying.insert(compared(&dir));
                    continue;
                }
                None => {}
            }
            let real_folder = entry
                .file_type()
                .is_ok_and(|kind| kind.is_dir() && !kind.is_symlink());
            if real_folder {
                if depth < DEPTH {
                    folders.push((path.clone(), depth + 1));
                    pending.push((path, depth + 1));
                } else {
                    staying.insert(compared(&dir));
                }
                continue;
            }
            // A file, or a link or junction: deleted as itself.
            match erase(&path) {
                Ok(gone) => {
                    let frees = gone.map_or(0, |gone| shared.frees(gone));
                    report.freed = report.freed.saturating_add(frees);
                    if depth == 0 {
                        report.removed += 1;
                    }
                }
                Err(refused) => {
                    staying.insert(compared(&dir));
                    refusal(keeper, refused, &mut |message| fail(&mut report, message));
                }
            }
        }
    }
    let mut errors = Vec::new();
    let gone = remove_emptied(&folders, &mut staying, keeper, &erase, &mut |message| {
        errors.push(message);
    });
    for message in errors {
        fail(&mut report, message);
    }
    report.removed += gone;
    report
}

/// The folders found in an emptied folder, deleted when nothing in them
/// stayed, those in a folder before it: how many directly in it went.
/// `fail` hears what could not be deleted.
fn remove_emptied(
    folders: &[(PathBuf, usize)],
    staying: &mut HashSet<String>,
    keeper: &Keeper,
    erase: &dyn Fn(&Path) -> Result<Option<Gone>, Refused>,
    fail: &mut dyn FnMut(String),
) -> u64 {
    let mut removed = 0;
    for (dir, depth) in folders.iter().rev() {
        let parent = dir.parent().map_or_else(String::new, compared);
        if staying.contains(&compared(dir)) || keeper.keeps_folder(dir) {
            staying.insert(parent);
            continue;
        }
        match erase(dir) {
            Ok(_) => {
                if *depth == 1 {
                    removed += 1;
                }
            }
            Err(Refused::Failed(_, error)) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {
                staying.insert(parent);
            }
            Err(refused) => {
                staying.insert(parent);
                refusal(keeper, refused, fail);
            }
        }
    }
    removed
}

/// The error text of `refused`, given to `fail`: none for what Clear keeps
/// quietly.
fn refusal(keeper: &Keeper, refused: Refused, fail: &mut dyn FnMut(String)) {
    match refused {
        Refused::Kept(real) => {
            if keeper.why(&real) == Some(Why::InUse) {
                fail(format!("{} is in use", plain(&real)));
            }
        }
        Refused::Outside(real) => fail(format!(
            "could not delete {}: it leads outside the folder being cleared",
            plain(&real)
        )),
        Refused::Failed(path, error) => fail(format!("could not delete {}: {error}", plain(&path))),
    }
}
