//! S-19.18: a scan folder's status, worked out each time by opening the
//! folder and then its folders, depth first, two levels down (a `snapshots`
//! folder one level more, a `hub` folder at the top as deep again), at most
//! [`OPENS`] opens, never opening another app's private folder or a folder
//! link ([`status`]).
//!
//! `ok` when everything opened (also when the opens ran out first);
//! otherwise the first refusal, by its error ([`refusal`]): `missing`,
//! `permission_denied` or `unreadable`; but `partial` when the refusal was
//! inside the folder and models were found in it. A folder that vanishes
//! during the walk is passed over.
//!
//! The report in `GET /admin/config` comes with feature 26 (PLAN-22.md
//! question 4); until then only the tests use this.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the report in GET /admin/config comes with feature 26 (PLAN-22.md question 4)"
    )
)]

use std::fs;
use std::io;
use std::path::Path;

use crate::settings::protected::is_private;

/// The most folders opened for one status.
pub(crate) const OPENS: usize = 64;

/// How many levels below the scan folder are opened.
const LEVELS: usize = 2;

/// A scan folder's status (S-19.18).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    /// Everything opened.
    Ok,
    /// Gone.
    Missing,
    /// Access denied.
    PermissionDenied,
    /// Any other error.
    Unreadable,
    /// A refusal inside the folder, with models found in it.
    Partial,
}

impl Status {
    /// The status as the report writes it.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Missing => "missing",
            Self::PermissionDenied => "permission_denied",
            Self::Unreadable => "unreadable",
            Self::Partial => "partial",
        }
    }
}

/// The Windows system errors S-19.18 reads as `missing`.
const MISSING_CODES: [i32; 11] = [2, 3, 15, 20, 21, 53, 55, 67, 161, 206, 267];

/// The Windows system errors S-19.18 reads as `permission_denied`.
const DENIED_CODES: [i32; 3] = [5, 65, 1314];

/// The status a failure to open a folder gives (S-19.18).
pub(crate) fn refusal(error: &io::Error) -> Status {
    let code = error.raw_os_error();
    if cfg!(windows) && code.is_some_and(|code| MISSING_CODES.contains(&code)) {
        Status::Missing
    } else if cfg!(windows) && code.is_some_and(|code| DENIED_CODES.contains(&code)) {
        Status::PermissionDenied
    } else {
        match error.kind() {
            io::ErrorKind::NotFound => Status::Missing,
            io::ErrorKind::PermissionDenied => Status::PermissionDenied,
            _ => Status::Unreadable,
        }
    }
}

/// One folder's entries: each name with whether it is a folder itself (a
/// link or junction to one is not).
pub(crate) type Opened = io::Result<Vec<(String, bool)>>;

/// Opens `folder` on disk, never following a link.
fn open_on_disk(folder: &Path) -> Opened {
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let folder_itself = fs::symlink_metadata(entry.path())
            .is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink());
        entries.push((name, folder_itself));
    }
    entries.sort_unstable();
    Ok(entries)
}

/// The status of the scan folder `folder`, in which `has_models` says
/// whether models were found.
pub(crate) fn status(folder: &Path, has_models: bool) -> Status {
    status_with(folder, has_models, &mut open_on_disk)
}

/// [`status`], each folder opened with `open`.
pub(crate) fn status_with(
    folder: &Path,
    has_models: bool,
    open: &mut dyn FnMut(&Path) -> Opened,
) -> Status {
    if is_private(folder) {
        return Status::Unreadable;
    }
    // A drive letter with no device now (a network drive not connected):
    // gone, from the table, never opened.
    if crate::library::browse::drives::without_device(folder) {
        return Status::Missing;
    }
    let mut opens = 0;
    let top = match open(folder) {
        Ok(entries) => entries,
        Err(error) => return refusal(&error),
    };
    opens += 1;
    // Depth first: (folder, levels still to open below it).
    let mut pending: Vec<(std::path::PathBuf, usize)> = below(folder, &top, LEVELS, true);
    while let Some((inner, levels)) = pending.pop() {
        if opens >= OPENS {
            break;
        }
        if is_private(&inner) {
            continue;
        }
        opens += 1;
        match open(&inner) {
            Ok(entries) => pending.extend(below(&inner, &entries, levels, false)),
            // A folder that vanished during the walk is passed over.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                let first = refusal(&error);
                return if has_models { Status::Partial } else { first };
            }
        }
    }
    Status::Ok
}

/// The folders among `entries` of `folder` to open next, last first so the
/// first is opened first, with the levels left below each: one fewer, a
/// `snapshots` folder one more, a `hub` folder at the top as deep again.
fn below(
    folder: &Path,
    entries: &[(String, bool)],
    levels: usize,
    top: bool,
) -> Vec<(std::path::PathBuf, usize)> {
    if levels == 0 {
        return Vec::new();
    }
    entries
        .iter()
        .rev()
        .filter(|(_, folder_itself)| *folder_itself)
        .map(|(name, _)| {
            let left = if top && name == "hub" {
                LEVELS
            } else if name == "snapshots" {
                levels
            } else {
                levels.saturating_sub(1)
            };
            (folder.join(name), left)
        })
        .collect()
}

#[cfg(test)]
#[path = "scan_status-tests.rs"]
mod tests;
