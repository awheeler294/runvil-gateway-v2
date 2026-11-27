//! Whether the Gateway or Workshop runs from the Runvil folder (step 4,
//! OVERNIGHT-DECISIONS.md 500), without stopping anything and without
//! looking for programs by name: a running program's file cannot be opened
//! for exclusive use, however it shows in Task Manager, and test Gateways
//! elsewhere are not affected. A file that cannot be checked for another
//! reason (read-only, not this account's to change) is never taken as free
//! either, and says so.

use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::find::{GATEWAY, WORKSHOP};

/// Whether a file is free to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Use {
    /// Missing, or nothing has it open.
    Free,
    /// A running program has it.
    Running,
    /// It cannot be checked for another reason.
    CannotCheck {
        /// The file.
        file: PathBuf,
        /// Why.
        error: String,
    },
}

/// Whether the file `path` is free.
#[must_use]
pub fn check(path: &Path) -> Use {
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.share_mode(0);
    }
    match options.open(path) {
        Ok(_) => Use::Free,
        Err(error) if error.kind() == ErrorKind::NotFound => Use::Free,
        Err(error) if in_use_by_another(&error) => Use::Running,
        Err(error) => Use::CannotCheck {
            file: path.to_path_buf(),
            error: error.to_string(),
        },
    }
}

/// Whether `error` says another program has the file open: Windows'
/// sharing and lock violations.
fn in_use_by_another(error: &std::io::Error) -> bool {
    /// `ERROR_SHARING_VIOLATION` and `ERROR_LOCK_VIOLATION`.
    const IN_USE: [i32; 2] = [32, 33];
    cfg!(windows)
        && error
            .raw_os_error()
            .is_some_and(|code| IN_USE.contains(&code))
}

/// Whether the folder's Gateway and Workshop are free.
#[must_use]
pub fn check_folder(folder: &Path) -> Use {
    [GATEWAY, WORKSHOP]
        .into_iter()
        .map(|name| check(&folder.join(name)))
        .find(|found| *found != Use::Free)
        .unwrap_or(Use::Free)
}
