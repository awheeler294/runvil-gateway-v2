//! Unpacking a downloaded build into the staging folder (S-13.12).
//!
//! The staging folder is emptied first. An entry that would land outside it
//! is refused. Unix permissions are kept where they mean something.

use std::fs::{self, File};
use std::io;
use std::path::Path;

use zip::ZipArchive;

use super::fetch::empty;

/// Unpacks the `.zip` at `archive` into `staging`, emptied first.
pub(crate) fn unpack(archive: &Path, staging: &Path) -> Result<(), String> {
    let name = archive
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    empty(staging)?;
    unpack_zip(archive, staging).map_err(|reason| format!("unpacking {name} failed ({reason})"))
}

/// Unpacks the `.zip` at `archive` into `folder` beside what is already
/// there, such as NVIDIA's libraries beside a CUDA build's program
/// (S-13.17).
pub(crate) fn unpack_beside(archive: &Path, folder: &Path) -> Result<(), String> {
    let name = archive
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    fs::create_dir_all(folder).map_err(|error| format!("unpacking {name} failed ({error})"))?;
    unpack_zip(archive, folder).map_err(|reason| format!("unpacking {name} failed ({reason})"))
}

/// The work of [`unpack`], with its reason when it fails.
fn unpack_zip(archive: &Path, staging: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|error| error.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|error| error.to_string())?;
    // Every name is checked before anything is written.
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).map_err(|error| error.to_string())?;
        if !stays_inside(entry.name_raw()) {
            return Err(format!(
                "the entry {:?} would land outside the staging folder",
                String::from_utf8_lossy(entry.name_raw())
            ));
        }
    }
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|error| error.to_string())?;
        let Some(relative) = entry.enclosed_name() else {
            return Err(format!(
                "the entry {:?} would land outside the staging folder",
                String::from_utf8_lossy(entry.name_raw())
            ));
        };
        let target = staging.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|error| error.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut out = File::create(&target).map_err(|error| error.to_string())?;
        io::copy(&mut entry, &mut out).map_err(|error| error.to_string())?;
        keep_permissions(&target, entry.unix_mode());
    }
    Ok(())
}

/// Whether the entry name `raw`, as the archive writes it, stays inside the
/// folder it is unpacked into: not absolute or rooted (`/`, `\`), no drive
/// letter (`C:`), and no `..` part. The zip library would quietly drop a
/// leading `/` or drive, so the raw name is judged.
fn stays_inside(raw: &[u8]) -> bool {
    let name = String::from_utf8_lossy(raw);
    let rooted = name.starts_with(['/', '\\']);
    let drive = name.as_bytes().get(1) == Some(&b':');
    let parent = name.split(['/', '\\']).any(|part| part == "..");
    !(name.is_empty() || rooted || drive || parent || name.contains('\0'))
}

/// Gives `path` the Unix permissions `mode` the archive records.
#[cfg(unix)]
fn keep_permissions(path: &Path, mode: Option<u32>) {
    use std::os::unix::fs::PermissionsExt as _;
    if let Some(mode) = mode {
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o7777));
    }
}

/// Windows files have no Unix permissions to keep.
#[cfg(not(unix))]
fn keep_permissions(_: &Path, _: Option<u32>) {}

#[cfg(test)]
#[path = "unpack-tests.rs"]
mod tests;
