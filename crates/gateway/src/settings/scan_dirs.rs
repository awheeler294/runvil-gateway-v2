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
//! (part 22e).

use std::path::{Component, Path};

use super::protected::{self, folded};

/// The setting's name in messages.
const SETTING: &str = "local.scan_dirs";

/// S-19.16 step 1.
const EMPTY: &str = "Path cannot be empty";

/// S-19.16 step 2.
const NETWORK: &str = "A network or device path can't be a scan folder: only folders on this computer's drives may be named (Windows would contact the computer it names).";

/// S-19.16 step 7.
const ROOT: &str = "The filesystem root cannot be registered";

/// S-19.16 step 8.
const CREDENTIAL: &str = "Credential or configuration directories are not allowed";

/// The folders `[local] scan_dirs` lists (`value`, already checked for
/// shape), without surrounding spaces, adding a problem for each one
/// refused, which is left out.
pub(super) fn checked(value: Option<&toml::Value>, problems: &mut Vec<String>) -> Vec<String> {
    let items = value
        .and_then(toml::Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut folders = Vec::new();
    for item in items {
        let text = match item {
            toml::Value::Table(table) => table.get("path").and_then(toml::Value::as_str),
            other => other.as_str(),
        };
        let Some(text) = text.map(str::trim) else {
            continue;
        };
        match refusal(text) {
            Some(message) => problems.push(format!("{SETTING} ({text}): {message}")),
            None => folders.push(text.to_owned()),
        }
    }
    folders
}

/// Why the scan folder written `text` (without surrounding spaces) is
/// refused at start-up, if it is.
fn refusal(text: &str) -> Option<String> {
    let path = Path::new(text);
    if text.is_empty() {
        Some(EMPTY.to_owned())
    } else if super::is_network_path(text) {
        Some(NETWORK.to_owned())
    } else if protected::is_private(path) {
        Some(protected::private_problem(SETTING, text))
    } else if is_root(text) {
        Some(ROOT.to_owned())
    } else if protected::credential_folder(path) {
        Some(CREDENTIAL.to_owned())
    } else {
        None
    }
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
