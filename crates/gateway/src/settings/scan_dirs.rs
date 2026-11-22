//! `[local] scan_dirs` at start-up (S-19.15, S-19.16).
//!
//! The steps of S-19.16 that apply to every folder, from its text alone, in
//! order: 1 blank, 2 another computer or a device (S-2.18), 3 another app's
//! private folder (S-2.19), 4 a leading `~` is the home folder, 7 a bare
//! drive or `/`, 8 a part named as a credential or configuration folder
//! (S-2.19). Each refusal reads `local.scan_dirs (<folder>): <message>`,
//! S-19.16's form, `<folder>` without its surrounding spaces; step 3's
//! message is S-2.19's own sentence. The steps that look at the disk (5, 6,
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
pub(super) fn checked(value: Option<&toml::Value>, problems: &mut Vec<String>) -> Vec<String> {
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
    problems: &mut Vec<String>,
) -> Vec<(String, bool)> {
    let items = value
        .and_then(toml::Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut folders = Vec::new();
    for item in items {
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
        match text_refusal(SETTING, text) {
            Some(message) => problems.push(format!("{SETTING} ({text}): {message}")),
            None => folders.push((text.to_owned(), subfolders)),
        }
    }
    folders
}

/// Why the scan folder written `text` (without surrounding spaces) is
/// refused by S-19.16's text steps, if it is; step 3's message names the
/// folder's `setting` (`local.scan_dirs`, or `--scan-dir`, S-1.5).
pub(crate) fn text_refusal(setting: &str, text: &str) -> Option<String> {
    early_refusal(setting, text).or_else(|| late_refusal(text))
}

/// S-19.16's steps 1 to 3 on the text `text` (see [`text_refusal`]).
pub(crate) fn early_refusal(setting: &str, text: &str) -> Option<String> {
    if text.is_empty() {
        Some(EMPTY.to_owned())
    } else if super::is_network_path(text) {
        Some(NETWORK.to_owned())
    } else if protected::is_private(Path::new(text)) {
        Some(protected::private_problem(setting, text))
    } else {
        None
    }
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
