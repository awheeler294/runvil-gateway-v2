//! Telling whether a path is inside a folder from their text alone, so a
//! real folder is never looked at on disk. Both are made absolute (from the
//! working folder, without touching the disk), `.` and `..` are worked out,
//! and names are compared ignoring case, as Windows does.

use std::path::{Component, Path, Prefix};

/// Whether `path` is `folder` or inside it.
pub(crate) fn inside(path: &Path, folder: &Path) -> bool {
    let path = parts(path);
    let folder = parts(folder);
    !folder.is_empty() && path.starts_with(&folder)
}

/// `path`'s parts, absolute, with `.` and `..` worked out and in lower
/// case; a drive written `\\?\C:` is the same as `C:`.
fn parts(path: &Path) -> Vec<String> {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut parts: Vec<String> = Vec::new();
    // The drive and the root are never popped by `..`.
    let mut fixed = 0;
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => {
                parts.push(match prefix.kind() {
                    Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
                        format!("{}:", char::from(drive).to_ascii_lowercase())
                    }
                    _ => prefix.as_os_str().to_string_lossy().to_lowercase(),
                });
                fixed = parts.len();
            }
            Component::RootDir => {
                parts.push(String::from("/"));
                fixed = parts.len();
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if parts.len() > fixed {
                    parts.pop();
                }
            }
            Component::Normal(name) => parts.push(name.to_string_lossy().to_lowercase()),
        }
    }
    parts
}
