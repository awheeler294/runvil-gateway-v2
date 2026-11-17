//! Working out where a path really is (R-41.4).
//!
//! A path is judged after `.` and `..` are worked out, with Windows'
//! long-path (`\\?\`) prefix removed, ignoring letter case on Windows, and
//! where links lead. It is walked one part at a time from the drive root, and
//! each part is compared with the guarded places *before* anything on disk is
//! looked at, so a guarded place (the real `~/.runvil`) is never opened, even
//! to find out where it leads.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// How many links one path may pass through before it counts as a loop.
const MAX_LINKS: usize = 40;

/// A path located on this computer, with the key it is compared by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Located {
    /// The path as located.
    pub(crate) path: PathBuf,
    /// Its parts, in lower case on Windows.
    key: Vec<String>,
}

impl Located {
    /// Locates an absolute path without looking at the disk.
    pub(crate) fn lexical(path: &Path) -> Self {
        let key = path
            .components()
            .map(|part| {
                let text = part.as_os_str().to_string_lossy();
                if cfg!(windows) {
                    text.to_lowercase()
                } else {
                    text.into_owned()
                }
            })
            .collect();
        Self {
            path: path.to_path_buf(),
            key,
        }
    }

    /// This place joined with one more part, without looking at the disk.
    pub(crate) fn join(&self, part: &str) -> Self {
        Self::lexical(&self.path.join(part))
    }

    /// Whether this place is `other` or inside it.
    pub(crate) fn is_at_or_inside(&self, other: &Self) -> bool {
        self.key.starts_with(&other.key)
    }

    /// Whether this place is strictly inside `other`.
    pub(crate) fn is_inside(&self, other: &Self) -> bool {
        self.key.len() > other.key.len() && self.is_at_or_inside(other)
    }
}

/// What judging a path found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Judged {
    /// Where the path really is.
    At(Located),
    /// The path is at or inside the guarded place with this index; the walk
    /// stopped there without looking at it.
    Guarded(usize),
    /// The path cannot be judged, and why.
    Unclear(String),
}

/// Removes Windows' long-path prefix: `\\?\C:\x` becomes `C:\x` and
/// `\\?\UNC\host\share` becomes `\\host\share`; `\??\` likewise.
fn without_long_prefix(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    for long in [r"\\?\", r"\??\"] {
        if let Some(rest) = text.strip_prefix(long) {
            if let Some(share) = rest.strip_prefix(r"UNC\") {
                return PathBuf::from(format!(r"\\{share}"));
            }
            let bytes = rest.as_bytes();
            if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
                return PathBuf::from(rest);
            }
        }
    }
    path.to_path_buf()
}

/// Makes `path` absolute against `cwd` and works out `.` and `..`, without
/// looking at the disk.
pub(crate) fn lexical(path: &Path, cwd: &Path) -> Result<PathBuf, String> {
    let path = without_long_prefix(path);
    let absolute = if path.is_absolute() {
        path
    } else {
        without_long_prefix(cwd).join(path)
    };
    if !absolute.is_absolute() {
        return Err(format!("{} is not an absolute path", absolute.display()));
    }
    let mut folded = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                folded.pop();
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => folded.push(part),
        }
    }
    Ok(folded)
}

/// Judges where `path` really is, stopping as soon as it reaches one of
/// `guards` (at or inside it).
pub(crate) fn judge(path: &Path, cwd: &Path, guards: &[Located]) -> Judged {
    match walk(path, cwd, guards) {
        Ok(judged) => judged,
        Err(why) => Judged::Unclear(why),
    }
}

/// Splits an absolute path into its base (drive and root) and its parts,
/// last part first, ready to be popped in order.
fn split(path: &Path) -> (PathBuf, Vec<PathBuf>) {
    let mut base = PathBuf::new();
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::Prefix(_) | Component::RootDir => base.push(part),
            Component::CurDir | Component::ParentDir | Component::Normal(_) => {
                parts.push(PathBuf::from(part.as_os_str()));
            }
        }
    }
    parts.reverse();
    (base, parts)
}

fn walk(path: &Path, cwd: &Path, guards: &[Located]) -> Result<Judged, String> {
    let (mut here, mut pending) = split(&lexical(path, cwd)?);
    let mut links = 0;
    let mut on_disk = true;
    while let Some(part) = pending.pop() {
        if part.as_os_str() == ".." {
            here.pop();
            continue;
        }
        if part.as_os_str() == "." {
            continue;
        }
        here.push(&part);
        let located = Located::lexical(&here);
        if let Some(index) = guards
            .iter()
            .position(|guard| located.is_at_or_inside(guard))
        {
            return Ok(Judged::Guarded(index));
        }
        if !on_disk {
            continue;
        }
        let kind = match fs::symlink_metadata(&here) {
            Ok(meta) => meta.file_type(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                on_disk = false;
                continue;
            }
            Err(error) => return Err(format!("{} cannot be read: {error}", here.display())),
        };
        if kind.is_symlink() {
            links += 1;
            if links > MAX_LINKS {
                return Err(format!("more than {MAX_LINKS} links at {}", here.display()));
            }
            let target = fs::read_link(&here)
                .map_err(|error| format!("link {} cannot be read: {error}", here.display()))?;
            here.pop();
            // On Windows `..` is worked out from the text, before links are
            // followed, so the target is folded the same way.
            let (base, parts) = split(&lexical(&target, &here)?);
            here = base;
            pending.extend(parts);
        } else {
            let real = fs::canonicalize(&here)
                .map_err(|error| format!("{} cannot be resolved: {error}", here.display()))?;
            here = without_long_prefix(&real);
        }
    }
    Ok(Judged::At(Located::lexical(&here)))
}
