//! Finding the workspace's crates, Rust files and manifest settings.

use std::fs;
use std::path::{Path, PathBuf};

/// One crate of the workspace (a folder under `crates/`).
#[derive(Debug, Clone)]
pub(crate) struct Crate {
    /// The package name.
    pub(crate) name: String,
    /// The crate's folder.
    pub(crate) dir: PathBuf,
    /// The text of its `Cargo.toml`.
    pub(crate) manifest: String,
}

/// Reads a file, naming it in the error.
pub(crate) fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// Every crate under `<root>/crates`, in name order.
pub(crate) fn crates(root: &Path) -> Result<Vec<Crate>, String> {
    let crates_dir = root.join("crates");
    let entries = fs::read_dir(&crates_dir)
        .map_err(|error| format!("cannot list {}: {error}", crates_dir.display()))?;
    let mut found = Vec::new();
    for entry in entries {
        let dir = entry
            .map_err(|error| format!("cannot list {}: {error}", crates_dir.display()))?
            .path();
        let manifest_path = dir.join("Cargo.toml");
        if !manifest_path.is_file() {
            continue;
        }
        let manifest = read(&manifest_path)?;
        let name = value(&manifest, "package", "name")
            .ok_or_else(|| format!("{} has no package name", manifest_path.display()))?;
        found.push(Crate {
            name,
            dir,
            manifest,
        });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// Every `.rs` file under `dir`, skipping `target` and hidden folders, in
/// path order.
pub(crate) fn rust_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let entries = fs::read_dir(&folder)
            .map_err(|error| format!("cannot list {}: {error}", folder.display()))?;
        for entry in entries {
            let entry =
                entry.map_err(|error| format!("cannot list {}: {error}", folder.display()))?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry
                .file_type()
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            if kind.is_dir() {
                if name != "target" && !name.starts_with('.') {
                    pending.push(path);
                }
            } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// `path` relative to `root`, with `/` separators, for messages.
pub(crate) fn shown(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.to_string_lossy().replace('\\', "/")
}

/// Whether the manifest has the table `[section]`.
pub(crate) fn has_section(manifest: &str, section: &str) -> bool {
    manifest
        .lines()
        .any(|line| header(line).is_some_and(|name| name == section))
}

/// The table name of a `[name]` header line, if the line is one.
fn header(line: &str) -> Option<&str> {
    let line = without_comment(line).trim();
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    Some(inner.trim())
}

fn without_comment(line: &str) -> &str {
    line.split_once('#').map_or(line, |(code, _)| code)
}

/// The value of `key` in the table `[section]`, quotes removed. Only plain
/// `key = value` lines are read; that is all the checks need.
pub(crate) fn value(manifest: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in manifest.lines() {
        if let Some(name) = header(line) {
            inside = name == section;
            continue;
        }
        if !inside {
            continue;
        }
        let Some((left, right)) = without_comment(line).split_once('=') else {
            continue;
        };
        if left.trim() == key {
            return Some(right.trim().trim_matches('"').to_owned());
        }
    }
    None
}

#[cfg(test)]
#[path = "workspace-tests.rs"]
mod tests;
