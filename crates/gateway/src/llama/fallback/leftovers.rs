//! Removing leftover processor-only copies at start-up (S-1.16), step 6 of
//! S-1.1, after S-1.15.
//!
//! Only folders directly in the runtime folder named
//! `llama-cpu-<16 hex digits>` are looked at, and only one whose owner file
//! names a process that is no longer running is removed. A folder without
//! an owner file, or whose owner file names no process id, is left alone;
//! so is anything else in the runtime folder.

use std::fs;
use std::io::Read as _;
use std::path::Path;
use std::time::Duration;

use super::copy::{OWNER_FILE, PREFIX, REMOVE_RETRY, remove_folder};
use crate::llama::identity;

/// Whether `name` is a copy's folder name: `llama-cpu-<16 hex digits>`.
pub(crate) fn is_copy_name(name: &str) -> bool {
    name.strip_prefix(PREFIX)
        .is_some_and(|hex| hex.len() == 16 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// The most of an owner file that is read.
const OWNER_LIMIT: u64 = 64;

/// The process id the owner file in `folder` names, if it names one; only
/// its first 64 bytes are read.
pub(crate) fn owner(folder: &Path) -> Option<u32> {
    let mut text = String::new();
    fs::File::open(folder.join(OWNER_FILE))
        .ok()?
        .take(OWNER_LIMIT)
        .read_to_string(&mut text)
        .ok()?;
    text.trim().parse().ok()
}

/// Removes every leftover copy in `runtime_dir` whose owner is no longer
/// running; `after_stopping` (S-1.15 stopped a model server) retries each
/// removal for 3 seconds. How many were removed.
pub(crate) fn remove(runtime_dir: &Path, after_stopping: bool) -> usize {
    remove_with(runtime_dir, after_stopping, identity::is_running)
}

/// [`remove`], with `running` telling whether a process id is running.
fn remove_with(runtime_dir: &Path, after_stopping: bool, running: impl Fn(u32) -> bool) -> usize {
    let Ok(entries) = fs::read_dir(runtime_dir) else {
        return 0;
    };
    let retry = if after_stopping {
        REMOVE_RETRY
    } else {
        Duration::ZERO
    };
    let mut removed = 0;
    for entry in entries.filter_map(Result::ok) {
        // A link (a junction, say) is never followed.
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if !is_folder || !is_copy_name(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let folder = entry.path();
        if owner(&folder).is_none_or(&running) {
            continue;
        }
        match remove_folder(&folder, retry) {
            Ok(()) => removed += 1,
            Err(error) => tracing::warn!(
                "cannot remove the leftover processor-only copy {} ({error}); the next start tries again",
                folder.display()
            ),
        }
    }
    if removed > 0 {
        tracing::info!("removed {removed} leftover processor-only llama.cpp copy(ies)");
    }
    removed
}

#[cfg(test)]
#[path = "leftovers-tests.rs"]
mod tests;
