//! `[local] scan_dirs` at start-up (S-19.15, S-19.16).
//!
//! The steps of S-19.16 that apply to every folder, from its text alone, in
//! order: 1 blank, 2 another computer or a device (S-2.18), 3 another app's
//! private folder (S-2.19), 4 a leading `~` is the home folder, 7 a bare
//! drive or `/`, 8 a part named as a credential or configuration folder
//! (S-2.19). Each refusal reads `local.scan_dirs (<folder>): <message>`,
//! S-19.16's form, `<folder>` without its surrounding spaces; step 3's
//! message is S-2.19's own sentence without its leading
//! `local.scan_dirs (<folder>)`, so the setting is not named twice
//! (OVERNIGHT-DECISIONS.md 227 and 346). The steps that look at the disk (5, 6,
//! 9 and 10) are for folders a staged edit adds and `--scan-dir` folders
//! ([`crate::library::disk::scan::checked_on_disk`]).

use std::path::{Component, Path};

use super::protected::{self, folded};

/// The setting's name in messages.
const SETTING: &str = "local.scan_dirs";

/// S-19.16 step 1.
const EMPTY: &str = "Path cannot be empty";

/// S-19.16 step 2.
pub(crate) const NETWORK: &str = "A network or device path can't be a scan folder: only folders on this computer's drives may be named (Windows would contact the computer it names).";

/// S-19.16 step 7.
const ROOT: &str = "The filesystem root cannot be registered";

/// S-19.16 step 8.
const CREDENTIAL: &str = "Credential or configuration directories are not allowed";

/// [`with_subfolders`] without the switches, for the tests.
#[cfg(test)]
pub(super) fn checked(
    value: Option<&toml::Value>,
    problems: &mut super::problem::Problems,
) -> Vec<String> {
    with_subfolders(value, problems)
        .into_iter()
        .map(|(text, _)| text)
        .collect()
}

/// The folders `[local] scan_dirs` lists (`value`, already checked for
/// shape), without surrounding spaces, adding a problem for each one
/// refused, which is left out; each with its `subfolders` switch (S-2.23; off
/// unless a table says `subfolders = true`).
pub(super) fn with_subfolders(
    value: Option<&toml::Value>,
    problems: &mut super::problem::Problems,
) -> Vec<(String, bool)> {
    listed(value, &mut |index, text, message| {
        problems.at(
            super::problem::Place::setting(SETTING).at(index),
            format!("{SETTING} ({text}): {message}"),
        );
    })
    .into_iter()
    .map(|(_, text, subfolders)| (text, subfolders))
    .collect()
}

/// The folders `[local] scan_dirs` lists (`value`) that S-19.16's text
/// steps accept, without surrounding spaces, each with its place in the
/// list and its `subfolders` switch (for the staged steps on disk).
pub(super) fn accepted(value: Option<&toml::Value>) -> Vec<(usize, String, bool)> {
    listed(value, &mut |_, _, _| {})
}

/// [`accepted`], giving each folder refused to `refused` with its place in
/// the list, its text and the refusal's message.
fn listed(
    value: Option<&toml::Value>,
    refused: &mut dyn FnMut(usize, &str, String),
) -> Vec<(usize, String, bool)> {
    let items = value
        .and_then(toml::Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut folders = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let (text, subfolders) = match item {
            toml::Value::Table(table) => (
                table.get("path").and_then(toml::Value::as_str),
                table
                    .get("subfolders")
                    .and_then(toml::Value::as_bool)
                    .unwrap_or(false),
            ),
            other => (other.as_str(), false),
        };
        let Some(text) = text.map(str::trim) else {
            continue;
        };
        match text_refusal(text) {
            Some(message) => refused(index, text, message),
            None => folders.push((index, text.to_owned(), subfolders)),
        }
    }
    folders
}

/// Why the `local.scan_dirs` folder written `text` (without surrounding
/// spaces) is refused by S-19.16's text steps, if it is. Step 3's message is
/// S-2.19's without its leading `local.scan_dirs (<folder>)`, which the
/// problem already starts with (OVERNIGHT-DECISIONS.md 227 and 346).
fn text_refusal(text: &str) -> Option<String> {
    early_reason(text).or_else(|| late_refusal(text))
}

/// A refusal by S-19.16's steps 1 to 3.
enum Early {
    /// Step 1 or 2, with its message.
    Message(&'static str),
    /// Step 3: inside another app's private folder.
    Private,
}

/// S-19.16's steps 1 to 3 on the text `text`.
fn early(text: &str) -> Option<Early> {
    if text.is_empty() {
        Some(Early::Message(EMPTY))
    } else if super::is_network_path(text) {
        Some(Early::Message(NETWORK))
    } else if protected::is_private(Path::new(text)) {
        Some(Early::Private)
    } else {
        None
    }
}

/// S-19.16's steps 1 to 3 on the text `text`; step 3's message is S-2.19's,
/// naming the folder's `setting` (`--scan-dir`, S-1.5).
pub(crate) fn early_refusal(setting: &str, text: &str) -> Option<String> {
    early(text).map(|refusal| match refusal {
        Early::Message(message) => message.to_owned(),
        Early::Private => protected::private_problem(setting, text),
    })
}

/// S-19.16's steps 1 to 3 on the text `text` of a `[local] scan_dirs`
/// folder: step 3's message is S-2.19's without its leading
/// `local.scan_dirs (<folder>)`, which the problem starts with.
pub(crate) fn early_reason(text: &str) -> Option<String> {
    early(text).map(|refusal| match refusal {
        Early::Message(message) => message.to_owned(),
        Early::Private => protected::PRIVATE_REASON.to_owned(),
    })
}

/// S-19.16's steps 7 and 8 on the text `text`, which come after the disk
/// steps 5 and 6 for a folder that is looked at on disk.
pub(crate) fn late_refusal(text: &str) -> Option<String> {
    let path = Path::new(text);
    if is_root(text) {
        Some(ROOT.to_owned())
    } else if protected::credential_folder(path) {
        Some(CREDENTIAL.to_owned())
    } else {
        None
    }
}

/// Where the scan folder written `text` leads: a leading `~` read as `home`
/// (S-19.16 step 4), a relative folder read from `base`, `.` and `..`
/// worked out from the text.
pub(crate) fn placed(text: &str, home: &Path, base: &Path) -> std::path::PathBuf {
    folded(&base.join(super::folders::expand(text, home)))
}

/// Whether `text` names a bare drive or `/`: once `.` and `..` are worked
/// out, a drive or root and no folder. A leading `~` is the home folder,
/// never a root.
fn is_root(text: &str) -> bool {
    if text.starts_with('~') {
        return false;
    }
    let path = folded(Path::new(text));
    let mut parts = path.components().peekable();
    parts.peek().is_some()
        && parts.all(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
}

#[cfg(test)]
#[path = "scan_dirs-tests.rs"]
mod tests;
