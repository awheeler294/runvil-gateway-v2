//! Links are judged before they are followed (S-2.18, S-2.19): every link
//! on the way to a path is read with `symlink_metadata` and `read_link`,
//! never followed to find out, and its target's text is checked first. A
//! target naming another computer or a device (S-2.18; a drive letter
//! Windows' own table calls another computer's, such as a mapped network
//! drive, counts too), or leading into another app's private folder
//! (S-2.19), is refused, and nothing beyond it is followed. Only "nothing
//! there" stops the walk as followable; any other error refuses. A relative target is read from the link's folder, `..`
//! worked out from the text. A Windows target written `\\?\C:\...` or
//! `\??\C:\...` (as links store them) is read as `C:\...`; any other such
//! target (`UNC`, a volume or a device) is refused.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::library::browse::drives::without_device;
use crate::settings::is_network_path;
use crate::settings::protected::{folded, is_private};

/// The most links followed on the way to one path, so a loop ends.
const HOPS: usize = 32;

/// `target` without a `\\?\` or `\??\` before a drive; `None` for another
/// target written with one of those (another computer, a volume, a device).
pub(crate) fn plain(target: &Path) -> Option<PathBuf> {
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
/// (S-2.18), no other app's private folder (S-2.19), and not a drive letter
/// with no device now (a disconnected network drive, never touched).
fn allowed_text(path: &Path) -> bool {
    !is_network_path(&path.to_string_lossy()) && !is_private(path) && !without_device(path)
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
    followable_where(path, &|_| true)
}

/// [`followable`], with `path` and every place a link on the way leads to
/// also given to `allowed` before anything there is looked at (the folder
/// browser: only this computer's own drives, S-19.21).
pub(crate) fn followable_where(path: &Path, allowed: &dyn Fn(&Path) -> bool) -> bool {
    let Some(path) = plain(path) else {
        return false;
    };
    if !allowed_text(&path) || !allowed(&path) {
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
        let meta = match fs::symlink_metadata(&current) {
            Ok(meta) => meta,
            // Nothing there: nothing further can be followed.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return true,
            // Any other answer: nothing is guessed.
            Err(_) => return false,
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
        let Some(leads) = target_allowed(&current, &stored).filter(|leads| allowed(leads)) else {
            return false;
        };
        let rest: Vec<OsString> = pending.drain(..).collect();
        pending.extend(leads.components().map(|part| part.as_os_str().to_owned()));
        pending.extend(rest);
        current = PathBuf::new();
    }
    true
}

/// Whether `path` is a folder itself, not a link (or junction) to one.
pub(crate) fn is_real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink())
}

/// Whether the file at `path` (a path with `/`) below the folder `base` is
/// reached without following anything unjudged: every folder on the way is
/// a folder itself, never a link or junction (such a folder is never
/// entered), and the file, when it is a link, may be followed
/// ([`followable`]).
pub(crate) fn plain_below(base: &Path, path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let Some((last, folders)) = parts.split_last() else {
        return false;
    };
    let mut place = base.to_path_buf();
    for folder in folders {
        place.push(folder);
        if !is_real_folder(&place) {
            return false;
        }
    }
    place.push(last);
    match fs::symlink_metadata(&place) {
        Ok(meta) if meta.file_type().is_symlink() => followable(&place),
        Ok(_) => true,
        Err(_) => false,
    }
}

/// The bytes of the small file at `path`, at most `most` of them, once
/// every link on the way is judged ([`followable`]); `None` when it may not
/// be followed, cannot be read or is longer than `most` bytes. It is opened
/// for reading only.
pub(crate) fn read_judged(path: &Path, most: u64) -> Option<Vec<u8>> {
    use std::io::Read as _;
    if !followable(path) {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(most.saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    (u64::try_from(bytes.len()).ok()? <= most).then_some(bytes)
}

/// The JSON object `bytes` hold (a UTF-8 byte-order mark allowed before
/// it), or `None` when they hold no JSON or something other than an object.
pub(crate) fn json_object(bytes: &[u8]) -> Option<serde_json::Map<String, serde_json::Value>> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match serde_json::from_slice(bytes).ok()? {
        serde_json::Value::Object(object) => Some(object),
        _ => None,
    }
}

#[cfg(test)]
#[path = "links-tests.rs"]
mod tests;
