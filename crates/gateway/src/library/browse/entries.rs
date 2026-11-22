//! A folder's entries, `has_models` and `model_files_here` (S-19.23), and
//! macOS `._` metadata files left out (S-19.45). Only reads.
//!
//! At most 2,000 entries are looked at (`truncated` when there were more).
//! For each, the name filters run first: a hidden name (starting with `.`)
//! only with `show_hidden`; never a credential or configuration folder's
//! name, another app's private folder or link folder, or the Gateway's own
//! folder of links to Ollama's files (S-2.19, R-56); a link or junction
//! only when its stored target, read and not followed ([`judged_link`]),
//! names no other computer or device, no other app's private folder and a
//! drive of this computer's own. Only then is the entry asked whether it is
//! a folder; one leading into a system folder is left out.
//!
//! `has_models`: the name starts with `models--`, or among the folder's
//! first 64 entries is a `.gguf` or `.safetensors` file, a `config.json` or
//! `adapter_config.json`, or a `models--...` folder, or a folder (itself,
//! not a link) for which one of those holds among its own first 64.
//! Sorted: folders with models, then plain, then hidden; by name, letter
//! case ignored.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;

use crate::library::disk::links::{followable_where, plain, target_allowed};
use crate::settings::protected::{credential_folder, is_private, never_walked, system_folder};

/// The most entries of a folder looked at.
const LOOKED: usize = 2_000;
/// The entries `model_files_here` comes from.
const FILES_LOOKED: usize = 200;
/// The entries of a folder `has_models` looks at.
const PEEK: usize = 64;

/// One subfolder (S-19.23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(inline)]
pub(crate) struct Entry {
    /// Its name.
    pub(crate) name: String,
    /// Whether it seems to hold models.
    pub(crate) has_models: bool,
    /// Whether its name starts with `.`.
    pub(crate) hidden: bool,
}

/// What decides the entries.
pub(super) struct Rules<'a> {
    /// Whether a path is on one of this computer's own drives.
    pub(super) local: &'a dyn Fn(&Path) -> bool,
    /// The Gateway's own folder of links to Ollama's files.
    pub(super) links: &'a Path,
    /// The system's variables.
    pub(super) var: &'a dyn Fn(&str) -> Option<OsString>,
}

/// A folder's listing.
#[derive(Debug, Clone, Default)]
pub(super) struct Listed {
    /// Its subfolders, sorted.
    pub(super) entries: Vec<Entry>,
    /// Whether more entries were there than were looked at.
    pub(super) truncated: bool,
    /// The model files among its first 200 entries, by name.
    pub(super) model_files_here: Vec<String>,
}

/// Whether `name` is a macOS metadata file's (S-19.45).
pub(crate) fn is_metadata(name: &str) -> bool {
    name.starts_with("._")
}

/// Whether `name` ends with `.<extension>`, letter case ignored.
pub(crate) fn has_extension(name: &str, extension: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

/// Whether `name` is a `.gguf` or `.safetensors` file's.
fn is_model_file(name: &str) -> bool {
    has_extension(name, "gguf") || has_extension(name, "safetensors")
}

/// Whether `name` is a model's or adapter's settings file's.
fn is_config(name: &str) -> bool {
    name.eq_ignore_ascii_case("config.json") || name.eq_ignore_ascii_case("adapter_config.json")
}

/// The folder `folder`, read as `read`, listed.
pub(super) fn listed(
    folder: &Path,
    read: fs::ReadDir,
    show_hidden: bool,
    rules: &Rules<'_>,
) -> Listed {
    let mut listed = Listed::default();
    for (at, entry) in read.enumerate() {
        if at >= LOOKED {
            listed.truncated = true;
            break;
        }
        let Some((name, kind)) = entry.ok().and_then(|entry| {
            Some((
                entry.file_name().into_string().ok()?,
                entry.file_type().ok()?,
            ))
        }) else {
            continue;
        };
        let hidden = name.starts_with('.');
        if is_metadata(&name) || (hidden && !show_hidden) {
            continue;
        }
        if at < FILES_LOOKED && !kind.is_dir() && is_model_file(&name) {
            listed.model_files_here.push(name.clone());
        }
        if let Some(entry) = folder_entry(folder, name, kind, rules) {
            listed.entries.push(entry);
        }
    }
    listed.entries.sort_by_cached_key(|entry| {
        let group = match (entry.has_models, entry.hidden) {
            (true, _) => 0,
            (false, false) => 1,
            (false, true) => 2,
        };
        (group, entry.name.to_lowercase(), entry.name.clone())
    });
    listed
        .model_files_here
        .sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    listed
}

/// Where the link at `link`, whose stored target is `stored`, leads, when
/// it may be followed: no other computer or device, no other app's private
/// folder (from the text, `\??\` and `\\?\` local forms read as local
/// paths), and on a drive `local` accepts.
pub(super) fn judged_link(
    link: &Path,
    stored: &Path,
    local: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    target_allowed(link, stored).filter(|leads| local(leads))
}

/// The entry `name` of `folder`, of kind `kind` (not followed), when it is
/// a folder the browser lists.
fn folder_entry(
    folder: &Path,
    name: String,
    kind: fs::FileType,
    rules: &Rules<'_>,
) -> Option<Entry> {
    let place = folder.join(&name);
    if credential_folder(Path::new(&name)) || never_walked(&place, rules.links) {
        return None;
    }
    let real = if kind.is_symlink() {
        let stored = fs::read_link(&place).ok()?;
        judged_link(&place, &stored, rules.local)?;
        // Only now is it asked whether it is a folder.
        if !followable_where(&place, rules.local) || !fs::metadata(&place).ok()?.is_dir() {
            return None;
        }
        let real = plain(&fs::canonicalize(&place).ok()?)?;
        if is_private(&real) || never_walked(&real, rules.links) || !(rules.local)(&real) {
            return None;
        }
        real
    } else if kind.is_dir() {
        place.clone()
    } else {
        return None;
    };
    if system_folder(&real, rules.var).is_some() {
        return None;
    }
    let has_models = name.starts_with("models--") || holds_models(&place, rules, true);
    Some(Entry {
        hidden: name.starts_with('.'),
        name,
        has_models,
    })
}

/// Whether a model file, a settings file or a `models--...` folder is among
/// the first 64 entries of `folder`, or, when `deeper`, of a folder among
/// them (itself, not a link).
fn holds_models(folder: &Path, rules: &Rules<'_>, deeper: bool) -> bool {
    let Ok(read) = fs::read_dir(folder) else {
        return false;
    };
    let mut below = Vec::new();
    for entry in read.take(PEEK).flatten() {
        let (Ok(name), Ok(kind)) = (entry.file_name().into_string(), entry.file_type()) else {
            continue;
        };
        if is_metadata(&name) {
            continue;
        }
        if kind.is_dir() {
            if name.starts_with("models--") {
                return true;
            }
            let place = folder.join(&name);
            if deeper && !credential_folder(Path::new(&name)) && !never_walked(&place, rules.links)
            {
                below.push(place);
            }
        } else if is_model_file(&name) || is_config(&name) {
            return true;
        }
    }
    below
        .iter()
        .any(|folder| holds_models(folder, rules, false))
}

#[cfg(test)]
#[path = "entries-tests.rs"]
mod tests;
