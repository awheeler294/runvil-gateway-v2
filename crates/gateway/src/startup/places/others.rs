//! Other apps' folders the Gateway reads models from (S-19.10, S-19.11,
//! S-19.13), worked out from the home folder and the environment (read
//! through a closure, never the process's own), so the test safeguard checks
//! them at start (R-41.3). Nothing here looks at the disk.
//!
//! - **LM Studio:** `~/.lmstudio/settings.json` (whose `downloadsFolder`
//!   names a third folder, read with part 22d), `~/.lmstudio/models` and
//!   `~/.cache/lm-studio/models`.
//! - **Ollama:** `OLLAMA_MODELS` when set and not empty, then
//!   `~/.ollama/models`. S-19.11's two Linux folders are left out until
//!   Linux and macOS are built (feature 40; PLAN-22.md question 1): on
//!   Windows they would name a real folder on the system drive.
//! - **Hermes:** its home folder is `%LOCALAPPDATA%\hermes` on Windows
//!   (`~/AppData/Local/hermes` without that variable), `~/.hermes`
//!   elsewhere. Its root is that folder when `HERMES_HOME` is not set, is
//!   empty or is inside it; the folder holding `profiles` when
//!   `HERMES_HOME` is `.../profiles/<name>`; else `HERMES_HOME`. Models are
//!   looked for in `<root>/models` and `<home>/models`.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use super::Place;

/// Other apps' folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Others {
    /// LM Studio's settings file, `~/.lmstudio/settings.json`.
    pub(crate) lm_studio_settings: PathBuf,
    /// LM Studio's models folders, `~/.lmstudio/models` and
    /// `~/.cache/lm-studio/models`.
    pub(crate) lm_studio: Vec<PathBuf>,
    /// Ollama's folders, in order.
    pub(crate) ollama: Vec<PathBuf>,
    /// Hermes' root folder.
    pub(crate) hermes_root: PathBuf,
    /// Hermes' models folders, `<root>/models` then `<home>/models`, once
    /// each.
    pub(crate) hermes_models: Vec<PathBuf>,
}

impl Others {
    /// Works out the folders from `home` and the variables read through
    /// `var`; an empty variable counts as not set.
    pub(crate) fn from_env(home: &Path, var: &dyn Fn(&str) -> Option<OsString>) -> Self {
        let set = |name: &str| {
            var(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let lm_studio_home = home.join(".lmstudio");
        let mut ollama: Vec<PathBuf> = set("OLLAMA_MODELS").into_iter().collect();
        ollama.push(home.join(".ollama").join("models"));
        let hermes_home = if cfg!(windows) {
            set("LOCALAPPDATA")
                .unwrap_or_else(|| home.join("AppData").join("Local"))
                .join("hermes")
        } else {
            home.join(".hermes")
        };
        let hermes_root = hermes_root(&hermes_home, set("HERMES_HOME"));
        let mut hermes_models = vec![hermes_root.join("models")];
        let home_models = hermes_home.join("models");
        if !hermes_models.contains(&home_models) {
            hermes_models.push(home_models);
        }
        Self {
            lm_studio_settings: lm_studio_home.join("settings.json"),
            lm_studio: vec![
                lm_studio_home.join("models"),
                home.join(".cache").join("lm-studio").join("models"),
            ],
            ollama,
            hermes_root,
            hermes_models,
        }
    }

    /// Each folder and file, named, for the test safeguard.
    #[cfg_attr(
        not(debug_assertions),
        expect(dead_code, reason = "only the test safeguard lists the places")
    )]
    pub(crate) fn places(&self) -> Vec<Place> {
        let place = |name, path: &PathBuf| Place {
            name,
            path: path.clone(),
        };
        let mut places = vec![place("LM Studio settings file", &self.lm_studio_settings)];
        places.extend(
            self.lm_studio
                .iter()
                .map(|path| place("LM Studio models folder", path)),
        );
        places.extend(
            self.ollama
                .iter()
                .map(|path| place("Ollama models folder", path)),
        );
        places.push(place("Hermes root folder", &self.hermes_root));
        places.extend(
            self.hermes_models
                .iter()
                .map(|path| place("Hermes models folder", path)),
        );
        places
    }
}

/// Hermes' root folder (S-19.13), given its home folder and `HERMES_HOME`.
fn hermes_root(hermes_home: &Path, variable: Option<PathBuf>) -> PathBuf {
    let Some(named) = variable else {
        return hermes_home.to_path_buf();
    };
    if parts(&named).starts_with(&parts(hermes_home)) {
        return hermes_home.to_path_buf();
    }
    let holder = named.parent().filter(|parent| {
        named.file_name().is_some()
            && parent
                .file_name()
                .is_some_and(|name| same_name(&name.to_string_lossy(), "profiles"))
    });
    match holder.and_then(Path::parent) {
        Some(root) => root.to_path_buf(),
        None => named,
    }
}

/// The parts of `path` after `.` and `..` are worked out, in lower case on
/// Windows, where letter case is ignored.
fn parts(path: &Path) -> Vec<String> {
    crate::settings::protected::folded(path)
        .components()
        .filter(|part| !matches!(part, Component::CurDir))
        .map(|part| {
            let text = part.as_os_str().to_string_lossy();
            if cfg!(windows) {
                text.to_lowercase()
            } else {
                text.into_owned()
            }
        })
        .collect()
}

/// Whether the names `a` and `b` are the same (letter case ignored on
/// Windows).
fn same_name(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

#[cfg(test)]
#[path = "others-tests.rs"]
mod tests;
