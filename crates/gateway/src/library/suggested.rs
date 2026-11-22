//! Suggested folders, `GET /admin/folders/suggested` (S-19.20): other
//! apps' folders that hold a downloaded model, for the scan-folder chips.
//!
//! The places, in order: LM Studio's folders (its `downloadsFolder`, then
//! `~/.lmstudio/models` and `~/.cache/lm-studio/models`, S-19.10), then
//! `OLLAMA_MODELS` and `~/.ollama/models` (S-19.11; its two Linux folders
//! come with feature 40), never Hermes'. Each is suggested once, as the disk
//! names it, when it is a folder that can be listed and holds a downloaded
//! model: an Ollama layout with a manifest naming a model layer whose file
//! is there ([`ollama::tags`]); or, breadth first (folders whose name starts
//! with `.` skipped, folder links never entered, at most 4,000 entries
//! looked at), a `.gguf` file that is not a calibration file (S-17.16), a
//! `.safetensors` file, or a weights `.bin` file ([`is_weights`]); files
//! are judged by name only, never opened. macOS `._` files never count
//! (S-19.45). A place refused by S-2.18 or S-2.19 (another computer or a
//! device, another app's private folder, a credential or system folder),
//! or on a drive that is not this computer's own, is never looked at.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::Library;
use super::browse::allowed::{real_folder, same};
use super::browse::{Setup, finished, has_extension, is_metadata};
use super::disk::lmstudio::downloads_folder;
use super::disk::ollama;
use crate::download::pick::is_calibration;
use crate::settings::protected::{credential_folder, never_walked, system_folder};

/// The most entries the walk looks at in one place.
const LOOKED: usize = 4_000;

/// Whether the file name `name` is a model's weights: a `.gguf` file that is
/// not a calibration file, a `.safetensors` file, or a `.bin` file named
/// `pytorch_model*`, `model*`, `adapter_model*` or `consolidated*` (letter
/// case ignored); never a macOS `._` file.
pub(crate) fn is_weights(name: &str) -> bool {
    if is_metadata(name) {
        return false;
    }
    if has_extension(name, "gguf") {
        return !is_calibration(name);
    }
    let lower = name.to_lowercase();
    has_extension(name, "safetensors")
        || (has_extension(name, "bin")
            && ["pytorch_model", "model", "adapter_model", "consolidated"]
                .iter()
                .any(|start| lower.starts_with(start)))
}

/// Whether a weights file is found breadth first under `folder`.
fn walk_finds_weights(folder: &Path, links: &Path) -> bool {
    let mut pending = VecDeque::from([folder.to_path_buf()]);
    let mut looked = 0;
    while let Some(folder) = pending.pop_front() {
        let Ok(read) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in read {
            looked += 1;
            if looked > LOOKED {
                return false;
            }
            let Ok(entry) = entry else {
                continue;
            };
            let (Ok(name), Ok(kind)) = (entry.file_name().into_string(), entry.file_type()) else {
                continue;
            };
            if kind.is_dir() {
                let place = folder.join(&name);
                if !name.starts_with('.')
                    && !credential_folder(Path::new(&name))
                    && !never_walked(&place, links)
                {
                    pending.push_back(place);
                }
            } else if is_weights(&name) {
                return true;
            }
        }
    }
    false
}

/// The suggested folders of `setup` (S-19.20), as the disk names them; the
/// system's variables read through `var`.
pub(crate) fn suggested(setup: &Setup, var: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let apps = &setup.apps;
    let mut places: Vec<PathBuf> = apps
        .lm_studio_settings
        .iter()
        .filter_map(|settings| downloads_folder(settings))
        .collect();
    places.extend(apps.lm_studio.iter().cloned());
    places.extend(apps.ollama.iter().cloned());
    let mut found: Vec<PathBuf> = Vec::new();
    for place in places {
        let Some(real) = real_folder(setup, &place) else {
            continue;
        };
        let refused = credential_folder(&place)
            || credential_folder(&real)
            || system_folder(&place, var).is_some()
            || system_folder(&real, var).is_some();
        if refused || found.iter().any(|known| same(known, &real)) {
            continue;
        }
        let holds = std::fs::read_dir(&real).is_ok()
            && (!ollama::tags(&real, &apps.links).is_empty()
                || walk_finds_weights(&real, &apps.links));
        if holds {
            found.push(real);
        }
    }
    found
}

impl Library {
    /// The suggested folders (S-19.20), read from the disk by the
    /// library's wait; or why the disk work failed.
    pub(crate) async fn suggested_folders(self: Arc<Self>) -> Result<Vec<PathBuf>, String> {
        let deadline = Instant::now() + self.wait;
        let setup = self.browse_setup();
        let work =
            tokio::task::spawn_blocking(move || suggested(&setup, &|name| std::env::var_os(name)));
        finished(work, deadline).await
    }
}

#[cfg(test)]
#[path = "suggested-tests.rs"]
mod tests;
