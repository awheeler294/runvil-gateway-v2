//! Deleting one file of Remove from disk (S-19.24, S-19.26), only inside
//! the models folder. The folders on a path are followed to where they
//! really lead (links and junctions included), but its last part is taken
//! as it is: a link there is only a link (S-19.26), so removing it never
//! touches what it leads to. The file is deleted only when it sits, so
//! located, inside the models folder, resolved too; a folder (a junction
//! included) is never deleted.
//!
//! On Windows the check and the deletion use one open handle: the file is
//! opened as itself (a link not followed), the handle's own final path is
//! checked, and the deletion is asked for on that same handle. So a folder
//! on the way swapped for a junction after the check cannot make it delete
//! anything else: the handle is the file that was checked. Elsewhere the
//! located path is checked, then deleted.
//!
//! Where the file is opened, its resolved path is also asked of the caller's
//! `keep` (the places Remove from disk never deletes from, the files the
//! `[[local_model]]` entries name, S-19.26), so a folder swapped meanwhile
//! for a junction into one of those cannot make it delete a kept file.
//!
//! The space a deletion frees is the file's size, or nothing for a link or
//! for a file whose bytes another name (a hard link) keeps.

use std::io;
use std::path::{Path, PathBuf};

use crate::library::disk::links::followable;

/// Why a file was not deleted.
#[derive(Debug)]
pub(crate) enum Refused {
    /// It sits outside the models folder: where.
    Outside(PathBuf),
    /// It sits, as opened, where Remove from disk never deletes (S-19.26):
    /// where.
    Kept(PathBuf),
    /// Deleting it failed: its path and why.
    Failed(PathBuf, io::Error),
}

/// `path` written for comparing: in lower case on Windows, where letter
/// case does not tell files apart.
pub(crate) fn compared(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

/// Whether the resolved path `path` is strictly inside the resolved folder
/// `folder`.
pub(crate) fn is_inside(folder: &Path, path: &Path) -> bool {
    let folder = compared(folder);
    let path = compared(path);
    let separator = std::path::MAIN_SEPARATOR;
    let start = if folder.ends_with(separator) {
        folder
    } else {
        format!("{folder}{separator}")
    };
    path.len() > start.len() && path.starts_with(&start)
}

/// `path` as people write it: a resolved Windows path without its `\\?\`
/// prefix (`\\?\UNC\` back to `\\`), so it reads, and is hidden, like any
/// other path (S-3.10).
pub(crate) fn plain(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text.into_owned()
    }
}

/// Where `path` really leads, when it exists.
pub(crate) fn resolved(path: &Path) -> io::Result<PathBuf> {
    judged(path)?;
    std::fs::canonicalize(path)
}

/// An error unless every link on the way to `path` may be followed
/// (S-2.18, S-2.19), judged from its target's text before any is.
fn judged(path: &Path) -> io::Result<()> {
    if followable(path) {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "a link on the way to {} leads to another computer, a device or another app's private folder",
            path.display()
        )))
    }
}

/// Where the file `path` names sits: its folder resolved, its own name as
/// it is (a link there is not followed).
pub(crate) fn located(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("the path names no file"))?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    judged(parent)?;
    Ok(std::fs::canonicalize(parent)?.join(name))
}

/// The space deleting a file frees: none for a link, or for a file whose
/// bytes another name (a hard link) keeps; else its size.
fn freed(link: bool, names: u64, size: u64) -> u64 {
    if link || names > 1 { 0 } else { size }
}

/// Says whether a file, at the resolved path it was opened at, must be kept
/// (S-19.26: a kept place, a file a `[[local_model]]` entry names).
pub(crate) type Keep<'a> = &'a dyn Fn(&Path) -> bool;

/// What deleting the file `path` names would free, when it sits inside
/// `folder` (the models folder, resolved) and `keep` lets it go; `None`
/// when there is no such file. Nothing is changed.
pub(crate) fn measure_inside(
    folder: &Path,
    keep: Keep<'_>,
    path: &Path,
) -> Result<Option<u64>, Refused> {
    imp::inside(folder, keep, path, false)
}

/// Deletes the file `path` names when it sits inside `folder` (the models
/// folder, resolved) and `keep`, asked where it was opened, lets it go:
/// the space freed, or `None` when there is no such file. Nothing is
/// deleted outside `folder`, nor what `keep` keeps, nor a folder, nor what
/// a link leads to.
pub(crate) fn delete_inside(
    folder: &Path,
    keep: Keep<'_>,
    path: &Path,
) -> Result<Option<u64>, Refused> {
    imp::inside(folder, keep, path, true)
}

#[cfg(windows)]
mod imp {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FileDispositionInfo, GetFileInformationByHandle, GetFinalPathNameByHandleW, SYNCHRONIZE,
        SetFileInformationByHandle,
    };

    use super::{Keep, Refused, freed, is_inside};

    /// The final path of the open `file`, its folders resolved.
    #[expect(
        unsafe_code,
        reason = "an open file's own path is read only through the Windows API (windows-sys)"
    )]
    fn final_path(file: &File) -> io::Result<PathBuf> {
        let mut buffer = vec![0u16; 512];
        loop {
            let capacity = u32::try_from(buffer.len()).map_err(io::Error::other)?;
            // SAFETY: the handle is open for the call; `buffer` holds
            // `capacity` characters and lives through it.
            let written = unsafe {
                GetFinalPathNameByHandleW(
                    file.as_raw_handle(),
                    buffer.as_mut_ptr(),
                    capacity,
                    FILE_NAME_NORMALIZED,
                )
            };
            let written = usize::try_from(written).map_err(io::Error::other)?;
            if written == 0 {
                return Err(io::Error::last_os_error());
            }
            if written < buffer.len() {
                buffer.truncate(written);
                return Ok(PathBuf::from(std::ffi::OsString::from_wide(&buffer)));
            }
            // Too small: `written` is the size needed, its NUL included.
            if written > 32_768 {
                return Err(io::Error::other("the file's path is too long"));
            }
            buffer = vec![0u16; written + 1];
        }
    }

    /// The open `file`'s attributes, size and number of names.
    #[expect(
        unsafe_code,
        reason = "a file's number of names is read only through the Windows API (windows-sys)"
    )]
    fn facts(file: &File) -> io::Result<(u32, u64, u64)> {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open for the call; `info` is a valid
        // BY_HANDLE_FILE_INFORMATION that lives through it.
        let read = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut info) };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        let size = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
        Ok((info.dwFileAttributes, size, u64::from(info.nNumberOfLinks)))
    }

    /// Asks Windows to delete the open `file` when it is closed.
    #[expect(
        unsafe_code,
        reason = "a file is deleted through its own handle only through the Windows API (windows-sys)"
    )]
    fn mark_deleted(file: &File) -> io::Result<()> {
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        let size = u32::try_from(size_of::<FILE_DISPOSITION_INFO>()).map_err(io::Error::other)?;
        // SAFETY: the handle is open with DELETE access; `info` is a valid
        // FILE_DISPOSITION_INFO of `size` bytes that lives through the call.
        let done = unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                (&raw const info).cast(),
                size,
            )
        };
        if done == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub(super) fn inside(
        folder: &Path,
        keep: Keep<'_>,
        path: &Path,
        delete: bool,
    ) -> Result<Option<u64>, Refused> {
        let failed = |error: io::Error| Refused::Failed(path.to_path_buf(), error);
        let access = if delete {
            DELETE | FILE_READ_ATTRIBUTES | SYNCHRONIZE
        } else {
            FILE_READ_ATTRIBUTES | SYNCHRONIZE
        };
        // The file itself: a link at the end is opened as the link.
        let opened = OpenOptions::new()
            .access_mode(access)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path);
        let file = match opened {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failed(error)),
        };
        let real = final_path(&file).map_err(failed)?;
        if !is_inside(folder, &real) {
            return Err(Refused::Outside(real));
        }
        if keep(&real) {
            return Err(Refused::Kept(real));
        }
        let (attributes, size, names) = facts(&file).map_err(failed)?;
        if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            return Err(failed(io::Error::other("it is not a file")));
        }
        let frees = freed(attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0, names, size);
        if delete {
            mark_deleted(&file).map_err(|error| Refused::Failed(real, error))?;
        }
        drop(file);
        Ok(Some(frees))
    }
}

#[cfg(not(windows))]
mod imp {
    use std::io;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    use super::{Keep, Refused, freed, is_inside, located};

    pub(super) fn inside(
        folder: &Path,
        keep: Keep<'_>,
        path: &Path,
        delete: bool,
    ) -> Result<Option<u64>, Refused> {
        let failed = |error: io::Error| Refused::Failed(path.to_path_buf(), error);
        let place = match located(path) {
            Ok(place) => place,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failed(error)),
        };
        if !is_inside(folder, &place) {
            return Err(Refused::Outside(place));
        }
        if keep(&place) {
            return Err(Refused::Kept(place));
        }
        let meta = match std::fs::symlink_metadata(&place) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failed(error)),
        };
        if meta.is_dir() {
            return Err(failed(io::Error::other("it is not a file")));
        }
        let frees = freed(meta.file_type().is_symlink(), meta.nlink(), meta.len());
        if delete {
            std::fs::remove_file(&place).map_err(|error| Refused::Failed(place, error))?;
        }
        Ok(Some(frees))
    }
}

#[cfg(test)]
#[path = "erase-tests.rs"]
pub(crate) mod tests;
