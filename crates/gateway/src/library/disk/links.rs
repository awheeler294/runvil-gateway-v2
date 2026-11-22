//! Links are judged before they are followed (S-2.18, S-2.19): every link
//! on the way to a path is read with `symlink_metadata` and `read_link`,
//! never followed to find out, and its target's text is checked first. A
//! target naming another computer or a device (S-2.18), or leading into
//! another app's private folder (S-2.19), is refused, and nothing beyond it
//! is followed. A relative target is read from the link's folder, `..`
//! worked out from the text. A Windows target written `\\?\C:\...` or
//! `\??\C:\...` (as links store them) is read as `C:\...`; any other such
//! target (`UNC`, a volume or a device) is refused.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::settings::is_network_path;
use crate::settings::protected::{folded, is_private};

/// The most links followed on the way to one path, so a loop ends.
const HOPS: usize = 32;

/// `target` without a `\\?\` or `\??\` before a drive; `None` for another
/// target written with one of those (another computer, a volume, a device).
fn plain(target: &Path) -> Option<PathBuf> {
    let text = target.to_string_lossy();
    let Some(rest) = text
        .strip_prefix(r"\\?\")
        .or_else(|| text.strip_prefix(r"\??\"))
    else {
        return Some(target.to_path_buf());
    };
    let bytes = rest.as_bytes();
    let drive = bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && bytes.get(2).is_none_or(|byte| matches!(byte, b'\\' | b'/'));
    drive.then(|| PathBuf::from(rest))
}

/// Whether `path`, as text, may be followed: no other computer or device
/// (S-2.18), no other app's private folder (S-2.19).
fn allowed_text(path: &Path) -> bool {
    !is_network_path(&path.to_string_lossy()) && !is_private(path)
}

/// Where the link at `link`, whose stored target is `target`, leads, as
/// text; `None` when that target may not be followed.
pub(crate) fn target_allowed(link: &Path, target: &Path) -> Option<PathBuf> {
    let target = plain(target)?;
    if !allowed_text(&target) {
        return None;
    }
    let folder = link.parent().unwrap_or(Path::new(""));
    let leads = folded(&folder.join(&target));
    allowed_text(&leads).then_some(leads)
}

/// Whether every link on the way to `path` may be followed, judged before
/// any is: each part is looked at with `symlink_metadata` on a path whose
/// earlier links were already judged and replaced by their targets.
pub(crate) fn followable(path: &Path) -> bool {
    let Some(path) = plain(path) else {
        return false;
    };
    if !allowed_text(&path) {
        return false;
    }
    let mut pending: VecDeque<OsString> = path
        .components()
        .map(|part| part.as_os_str().to_owned())
        .collect();
    let mut current = PathBuf::new();
    let mut hops = 0;
    while let Some(part) = pending.pop_front() {
        match Path::new(&part).components().next() {
            Some(Component::CurDir) | None => continue,
            Some(Component::ParentDir) => {
                current.pop();
                continue;
            }
            Some(Component::Prefix(_) | Component::RootDir) => {
                current.push(&part);
                continue;
            }
            Some(Component::Normal(_)) => current.push(&part),
        }
        let Ok(meta) = fs::symlink_metadata(&current) else {
            // Nothing there: nothing further can be followed.
            return true;
        };
        if !meta.file_type().is_symlink() {
            continue;
        }
        hops += 1;
        let Ok(stored) = fs::read_link(&current) else {
            return false;
        };
        if hops > HOPS {
            return false;
        }
        let Some(leads) = target_allowed(&current, &stored) else {
            return false;
        };
        let rest: Vec<OsString> = pending.drain(..).collect();
        pending.extend(leads.components().map(|part| part.as_os_str().to_owned()));
        pending.extend(rest);
        current = PathBuf::new();
    }
    true
}

#[cfg(test)]
#[path = "links-tests.rs"]
mod tests;
