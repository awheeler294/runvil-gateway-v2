//! S-19.10: LM Studio's models, only ever read.
//!
//! LM Studio's folders are the `downloadsFolder` text in
//! `~/.lmstudio/settings.json` ([`downloads_folder`]: read with or without a
//! byte-order mark; a missing or unreadable file, or a value that is not
//! text, is ignored, and so is a relative path, never read from the working
//! folder), `~/.lmstudio/models` and `~/.cache/lm-studio/models`.
//! In each, the GGUF files directly in it, directly in each folder in it
//! and directly in each folder inside those (LM Studio's `publisher/model`
//! layout) are found ([`models`]), at most [`ENTRIES`] entries looked at
//! in each folder on its own (OVERNIGHT-DECISIONS.md 358, as for Ollama and
//! Hermes, 346), with S-19.9's rules for each folder ([`super::folder`]): a folder's own
//! files first, then each folder in name order. Each is a model named by
//! its file's full path (S-9.8).
//!
//! A folder link is never entered and a file link is judged before it is
//! followed ([`super::folder::entries`]); another app's private folder and
//! the Gateway's own link folder are never entered (S-2.19, R-56). Test
//! builds read the `downloadsFolder` only once the test safeguard has
//! passed it (R-41.3), so a test never reads a real folder.

use std::path::{Path, PathBuf};

use super::folder::{FolderModel, Kind, entries, files, models as picked};
use super::links::{json_object, read_judged};
use crate::settings::protected::never_walked;

/// The most entries looked at in each folder of an LM Studio folder, each
/// folder on its own (OVERNIGHT-DECISIONS.md 358).
pub(crate) const ENTRIES: usize = 2_000;

/// The most bytes of LM Studio's settings file read.
const SETTINGS_BYTES: u64 = 4 * 1024 * 1024;

/// The `downloadsFolder` that LM Studio's settings file `settings` names,
/// when it is text (and, in test builds, the test safeguard passes it).
pub(crate) fn downloads_folder(settings: &Path) -> Option<PathBuf> {
    let object = read_judged(settings, SETTINGS_BYTES).and_then(|bytes| json_object(&bytes))?;
    let folder = PathBuf::from(object.get("downloadsFolder")?.as_str()?);
    // A relative folder is never read from the working folder.
    (folder.is_absolute() && safeguard_passes(&folder)).then_some(folder)
}

/// Whether the test safeguard passes `folder` (R-41.3): inside the
/// temporary folder. Release builds have no safeguard.
#[cfg(debug_assertions)]
fn safeguard_passes(folder: &Path) -> bool {
    use crate::startup::places::Place;
    use crate::startup::safeguard::{System, check};
    let place = Place {
        name: "LM Studio downloads folder",
        path: folder.to_path_buf(),
    };
    match System::current().and_then(|system| check(&[place], &system)) {
        Ok(()) => true,
        Err(refusal) => {
            tracing::warn!("{refusal}; it is not read");
            false
        }
    }
}

/// Whether the test safeguard passes `folder`: release builds have none.
#[cfg(not(debug_assertions))]
fn safeguard_passes(_folder: &Path) -> bool {
    true
}

/// The models in the LM Studio folder `folder`, in S-19.10's order, never
/// entering the Gateway's own link folder `links`.
pub(crate) fn models(folder: &Path, links: &Path) -> Vec<FolderModel> {
    let mut found = Vec::new();
    walk(folder, links, 0, &mut found);
    found
}

/// The models in `folder`, `depth` folders below an LM Studio folder, and
/// in its folders down to two below, into `found`; at most [`ENTRIES`]
/// entries looked at in each folder.
fn walk(folder: &Path, links: &Path, depth: usize, found: &mut Vec<FolderModel>) {
    let mut budget = ENTRIES;
    let listed = entries(folder, &mut budget);
    found.extend(picked(folder, &files(&listed), usize::MAX));
    if depth >= 2 {
        return;
    }
    for (name, kind) in &listed {
        let inner = folder.join(name);
        if *kind == Kind::Folder && !never_walked(&inner, links) {
            walk(&inner, links, depth + 1, found);
        }
    }
}

#[cfg(test)]
#[path = "lmstudio-tests.rs"]
mod tests;
