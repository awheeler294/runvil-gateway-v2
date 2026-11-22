//! S-19.8: the GGUF files put into the models folder by hand. The files
//! directly in the models folder and those directly in each folder directly
//! inside it (not deeper, so the downloads in `<org>/<repo>/` are not among
//! them) are found, entries in name order, at most [`ENTRIES`] looked at
//! together, with S-19.9's rules for each folder ([`super::folder`]): the
//! models folder's own files first, then each folder in name order. Each is
//! a model named by its file's full path (S-9.8).
//!
//! A folder link is never entered and a file link is judged before it is
//! followed ([`super::folder::entries`]); a folder inside another app's
//! private folder is never read (S-2.19).

use std::path::Path;

use super::folder::{FolderModel, Kind, entries, files, models};
use crate::settings::protected::is_private;

/// The most entries looked at, counted together (S-19.8).
pub(crate) const ENTRIES: usize = 2_000;

/// The files put into `models_dir` by hand, in S-19.8's order.
pub(crate) fn hand_put(models_dir: &Path) -> Vec<FolderModel> {
    let mut budget = ENTRIES;
    let top = entries(models_dir, &mut budget);
    let mut found = models(models_dir, &files(&top), usize::MAX);
    for (name, kind) in &top {
        let inner_dir = models_dir.join(name);
        if *kind != Kind::Folder || is_private(&inner_dir) {
            continue;
        }
        let inner = entries(&inner_dir, &mut budget);
        found.extend(models(&inner_dir, &files(&inner), usize::MAX));
    }
    found
}

#[cfg(test)]
#[path = "models_folder-tests.rs"]
mod tests;
