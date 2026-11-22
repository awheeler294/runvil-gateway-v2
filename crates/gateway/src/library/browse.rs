//! The folder browser, `GET /admin/folders?path=&show_hidden=` (S-19.21 to
//! S-19.23): a folder's subfolders, inside allowed places only
//! ([`allowed`]), so the owner can pick a scan folder by browsing. Its
//! entries are in [`entries`], its routes (with the suggestions of
//! S-19.20, [`super::suggested`]) in [`routes`].
//!
//! The path is worked out from its text (empty or `~` is the home folder,
//! `~/...` inside it, a relative path from the working folder, `.` and `..`
//! from the text) and checked in S-19.22's order. Steps 1 and 2 read text
//! only, so another computer or a device is never contacted (S-2.18) and
//! another app's private folder never touched (S-2.19). Before any file
//! call the path's drive must be one of this computer's own, judged from
//! Windows' table of drives without touching any ([`drives`]): a mapped
//! network drive is refused as step 1 refuses another computer (before
//! step 2), and a drive letter not in use is treated as not existing. A
//! path on a removable or CD drive outside the allowed places is refused
//! with step 5's words before it is looked at. Links on the way are judged
//! by their stored targets' text, drives included, before they are
//! followed: one to another computer's drive gets step 1's refusal, one
//! that may not be followed otherwise is refused as a private folder (as
//! `POST /admin/reveal` does); another app's link folder and the Gateway's
//! own Ollama link folder are refused like a private folder (R-56).
//! Nothing is written: folders are only listed.
//!
//! The disk work runs on its own thread and is waited for at most the
//! library's wait; past it, 500 `blocking_task_failed`.

pub(crate) mod allowed;
pub(crate) mod drives;
mod entries;
mod routes;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use schemars::JsonSchema;
use serde::Serialize;

use super::Library;
use super::disk::links::{followable_where, plain};
use super::disk::others::OtherApps;
use crate::settings::is_network_path;
use crate::settings::protected::{
    credential_folder, folded, is_private, never_walked, system_folder,
};
use drives::{Kind, Place, Table, classify, drive_letter, place_of};
pub(crate) use entries::Entry;
pub(crate) use entries::{has_extension, is_metadata};

/// What the folder browser and the suggestions look at besides the
/// library's places.
#[derive(Debug, Clone)]
pub(crate) struct Folders {
    /// The home folder.
    pub(crate) home: PathBuf,
    /// Windows' table of drive letters.
    pub(crate) drives: Arc<dyn Table>,
    /// Whether drive roots are allowed places and suggestions (not in test
    /// builds, PLAN-22.md question 2).
    pub(crate) list_drives: bool,
}

impl Default for Folders {
    fn default() -> Self {
        Self {
            home: PathBuf::new(),
            drives: Arc::new(drives::System),
            list_drives: false,
        }
    }
}

/// Everything one look needs.
#[derive(Debug, Clone)]
pub(crate) struct Setup {
    /// The home folder and the drives.
    pub(crate) folders: Folders,
    /// The Hugging Face cache in use.
    pub(crate) cache: Option<PathBuf>,
    /// The scan folders.
    pub(crate) scan: Vec<PathBuf>,
    /// Other apps' folders, and the Gateway's own Ollama link folder.
    pub(crate) apps: OtherApps,
}

impl Setup {
    /// Whether the full path `path` is on one of this computer's own
    /// drives, judged without touching any.
    pub(crate) fn local(&self, path: &Path) -> bool {
        place_of(self.folders.drives.as_ref(), path) == Place::Local
    }
}

/// `GET /admin/folders`'s answer (S-19.23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
// Written in place, not as a named shape, so the page's generated types
// (`web/src/types/api.ts`) stay under 500 lines.
#[schemars(inline)]
pub(crate) struct Listing {
    /// The folder, as the disk names it.
    pub(crate) current: String,
    /// The folder above, when it is inside an allowed place; else null
    /// (also at a drive's top).
    pub(crate) parent: Option<String>,
    /// Its subfolders: with models first, then plain, then hidden.
    pub(crate) entries: Vec<Entry>,
    /// Folders to start from: the home folder, the drive roots,
    /// `~/.cache/huggingface/hub`, the scan folders and other apps' folders.
    pub(crate) suggestions: Vec<String>,
    /// Whether it holds more than the 2,000 entries looked at.
    pub(crate) truncated: bool,
    /// The `.gguf` and `.safetensors` files among its first 200 entries,
    /// by name.
    pub(crate) model_files_here: Vec<String>,
}

/// Why a folder is not listed (S-19.22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// Another computer or a device (step 1).
    Network,
    /// Another app's private folder (steps 2 and 4): the path.
    Private(String),
    /// It does not exist, inside an allowed place (step 3): the path.
    Missing(String),
    /// Not inside an allowed place (steps 3 and 5).
    NotAllowed,
    /// A credential or configuration folder (step 6).
    Credential,
    /// A system folder (step 7).
    System,
    /// Not a folder (step 8): the path.
    NotFolder(String),
    /// Listing it was refused (step 9): the path.
    Denied(String),
    /// It could not be listed (step 9): the path.
    Unreadable(String),
    /// The disk work failed or ran out of time: why.
    Task(String),
}

/// `path` as text.
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The folder `asked` names, from its text: empty or `~` the home folder
/// `home`, `~/...` inside it, a relative path from the working folder,
/// `.` and `..` worked out.
fn worked_out(asked: &str, home: &Path) -> PathBuf {
    let asked = asked.trim();
    let path = if asked.is_empty() || asked == "~" {
        home.to_path_buf()
    } else if let Some(rest) = asked
        .strip_prefix("~/")
        .or_else(|| asked.strip_prefix("~\\"))
    {
        home.join(rest)
    } else {
        PathBuf::from(asked)
    };
    let absolute = std::path::absolute(&path).unwrap_or(path);
    folded(&absolute)
}

/// The folder `asked` names, checked in S-19.22's order and listed
/// (S-19.23), hidden entries only with `show_hidden`; the system's
/// variables read through `var`.
pub(crate) fn browse(
    setup: &Setup,
    asked: &str,
    show_hidden: bool,
    var: &dyn Fn(&str) -> Option<OsString>,
) -> Result<Listing, Refusal> {
    // 1. Another computer or a device, as given, then worked out.
    if is_network_path(asked) {
        return Err(Refusal::Network);
    }
    let path = worked_out(asked, &setup.folders.home);
    if is_network_path(&text(&path)) || plain(&path).is_none() {
        return Err(Refusal::Network);
    }
    // A drive not this computer's is never touched (still step 1).
    let drives = setup.folders.drives.as_ref();
    let place = place_of(drives, &path);
    if place == Place::Remote {
        return Err(Refusal::Network);
    }
    // 2. Another app's private folder or link folder, from the text.
    let links = &setup.apps.links;
    let private = || Refusal::Private(text(&path));
    if is_private(&path) || never_walked(&path, links) {
        return Err(private());
    }
    let places = allowed::places(setup, var);
    // A removable or CD drive is looked at only inside an allowed place
    // (decision 298): outside, step 5's refusal comes without looking.
    let removable =
        drive_letter(&path).map(|letter| classify(drives, letter)) == Some(Kind::OtherLocal);
    if removable && !allowed::inside(&path, &places.allowed) {
        return Err(Refusal::NotAllowed);
    }
    if place == Place::Local {
        // Links on the way: one into a private folder (or not followable),
        // or to another computer's drive.
        if !followable_where(&path, &|_| true) {
            return Err(private());
        }
        if !followable_where(&path, &|place| setup.local(place)) {
            return Err(Refusal::Network);
        }
    }
    let local = |place: &Path| setup.local(place);
    // 3. It does not exist.
    if place == Place::Absent || !path.exists() {
        let named = if place == Place::Local {
            allowed::as_disk_names(&path, &local)
        } else {
            path.clone()
        };
        return Err(if allowed::inside(&named, &places.allowed) {
            Refusal::Missing(text(&path))
        } else {
            Refusal::NotAllowed
        });
    }
    // 4. Where it really leads.
    let real = match std::fs::canonicalize(&path) {
        Ok(real) => plain(&real).ok_or(Refusal::Network)?,
        Err(error) => return Err(unreadable(&error, &path)),
    };
    if !local(&real) {
        return Err(Refusal::Network);
    }
    if is_private(&real) || never_walked(&real, links) {
        return Err(private());
    }
    // 5. Inside an allowed place.
    if !allowed::inside(&real, &places.allowed) {
        return Err(Refusal::NotAllowed);
    }
    // 6, 7. Credential, configuration and system folders.
    if credential_folder(&path) || credential_folder(&real) {
        return Err(Refusal::Credential);
    }
    if system_folder(&path, var).is_some() || system_folder(&real, var).is_some() {
        return Err(Refusal::System);
    }
    // 8. A folder.
    if !real.is_dir() {
        return Err(Refusal::NotFolder(text(&path)));
    }
    // 9. Listed.
    let opened = std::fs::read_dir(&real).map_err(|error| unreadable(&error, &path))?;
    let rules = entries::Rules {
        local: &local,
        links,
        var,
    };
    let listed = entries::listed(&real, opened, show_hidden, &rules);
    let parent = real
        .parent()
        .filter(|parent| allowed::inside(parent, &places.allowed))
        .map(text);
    Ok(Listing {
        current: text(&real),
        parent,
        entries: listed.entries,
        suggestions: places.suggestions.iter().map(|place| text(place)).collect(),
        truncated: listed.truncated,
        model_files_here: listed.model_files_here,
    })
}

/// Step 9's refusal of `path` for `error`.
fn unreadable(error: &std::io::Error, path: &Path) -> Refusal {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        Refusal::Denied(text(path))
    } else {
        Refusal::Unreadable(text(path))
    }
}

/// `work`'s result, unless it stops or does not end by `deadline`: then
/// why.
pub(super) async fn finished<T>(
    work: tokio::task::JoinHandle<T>,
    deadline: Instant,
) -> Result<T, String> {
    match tokio::time::timeout(super::left(deadline), work).await {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(error)) => Err(format!("the disk work stopped: {error}")),
        Err(_) => Err("the disk did not answer in time".to_owned()),
    }
}

impl Library {
    /// The same library, browsing from the home folder and drives of
    /// `folders`.
    #[must_use]
    pub(crate) fn with_folders(mut self, folders: Folders) -> Self {
        self.folders = folders;
        self
    }

    /// What one look needs, from the library's places.
    pub(super) fn browse_setup(&self) -> Setup {
        Setup {
            folders: self.folders.clone(),
            cache: self.sources.cache.clone(),
            scan: self
                .sources
                .scan
                .iter()
                .map(|dir| dir.path.clone())
                .collect(),
            apps: self.sources.apps.clone(),
        }
    }

    /// The folder `asked` names, listed (S-19.21 to S-19.23), read from
    /// the disk by the library's wait.
    pub(crate) async fn browse(
        self: Arc<Self>,
        asked: String,
        show_hidden: bool,
    ) -> Result<Listing, Refusal> {
        let deadline = Instant::now() + self.wait;
        let setup = self.browse_setup();
        let work = tokio::task::spawn_blocking(move || {
            browse(&setup, &asked, show_hidden, &|name| std::env::var_os(name))
        });
        finished(work, deadline)
            .await
            .unwrap_or_else(|reason| Err(Refusal::Task(reason)))
    }
}

#[cfg(test)]
#[path = "browse-tests.rs"]
mod tests;
