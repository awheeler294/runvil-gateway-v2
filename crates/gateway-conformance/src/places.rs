//! The folders and files a Gateway would use, worked out from the
//! environment it is given, from the contract and the plan alone (never the
//! Gateway's code): `<home>/.runvil/run` and `logs` (C-1.1, C-12.5), the MVP's
//! own `<home>/.runvil/gateway-v2` (PLAN.md decision 1), the Hugging Face
//! cache (S-2.17) and the temporary folder.

use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

use crate::HarnessError;

/// One place a Gateway would use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// What it is.
    pub name: &'static str,
    /// Where it is.
    pub path: PathBuf,
    /// Whether it may be the test folder itself (the temporary folder);
    /// every other place must be strictly inside it.
    pub may_be_root: bool,
}

/// The value of `name` in `env` (letter case ignored on Windows); an empty
/// value counts as not set.
fn lookup(env: &[(OsString, OsString)], name: &str) -> Option<PathBuf> {
    let same = |key: &OsStr| {
        if cfg!(windows) {
            key.eq_ignore_ascii_case(name)
        } else {
            key == name
        }
    };
    env.iter()
        .rev()
        .find(|(key, _)| same(key))
        .map(|(_, value)| value)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Every place a Gateway given `env` would use. A missing home or temporary
/// folder variable gives an empty path, which is never inside a test folder.
#[must_use]
pub fn gateway_places(env: &[(OsString, OsString)]) -> Vec<Place> {
    let home_variable = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let temp_variable = if cfg!(windows) { "TMP" } else { "TMPDIR" };
    let home = lookup(env, home_variable).unwrap_or_default();
    let runvil = home.join(".runvil");
    let run = runvil.join("run");
    let own = runvil.join("gateway-v2");
    let hf_cache = lookup(env, "HF_HUB_CACHE")
        .or_else(|| lookup(env, "HF_HOME").map(|hf_home| hf_home.join("hub")))
        .unwrap_or_else(|| home.join(".cache").join("huggingface").join("hub"));
    let place = |name, path: PathBuf| Place {
        name,
        path,
        may_be_root: false,
    };
    let mut places = vec![Place {
        name: "temporary folder",
        path: lookup(env, temp_variable).unwrap_or_default(),
        may_be_root: true,
    }];
    if cfg!(windows) {
        places.push(Place {
            name: "temporary folder (TEMP)",
            path: lookup(env, "TEMP").unwrap_or_default(),
            may_be_root: true,
        });
    }
    places.extend([
        place("home folder", home.clone()),
        place("state folder", runvil.clone()),
        place("run folder", run.clone()),
        place("discovery file", run.join("gateway.json")),
        place("instance lock", run.join("gateway.instance.lock")),
        place("launch lock", run.join("gateway.json.lock")),
        place("logs folder", runvil.join("logs")),
        place("log file", runvil.join("logs").join("gateway.log")),
        place("Gateway v2 folder", own.clone()),
        place("settings file", own.join("settings.toml")),
        place("llama.cpp folder", own.join("llama.cpp")),
        place("models folder", own.join("models")),
        place("Hugging Face cache", hf_cache),
    ]);
    places
}

/// The parts of an absolute path after `.` and `..` are worked out and the
/// `\\?\` prefix removed, in lower case on Windows; `None` for a relative
/// path.
fn parts(path: &Path) -> Option<Vec<String>> {
    let text = path.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let path = Path::new(text);
    if !path.is_absolute() {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                let text = part.as_os_str().to_string_lossy();
                parts.push(if cfg!(windows) {
                    text.to_lowercase()
                } else {
                    text.into_owned()
                });
            }
        }
    }
    Some(parts)
}

/// Checks that every place is inside `root` (or is `root`, where allowed).
///
/// # Errors
///
/// [`HarnessError::Outside`] for the first place that is not.
pub(crate) fn check_inside(root: &Path, places: &[Place]) -> Result<(), HarnessError> {
    let root_parts = parts(root);
    for place in places {
        let inside = match (&root_parts, parts(&place.path)) {
            (Some(root_parts), Some(place_parts)) => {
                place_parts.starts_with(root_parts)
                    && (place.may_be_root || place_parts.len() > root_parts.len())
            }
            _ => false,
        };
        if !inside {
            return Err(HarnessError::Outside {
                name: place.name,
                path: place.path.clone(),
                root: root.to_path_buf(),
            });
        }
    }
    Ok(())
}
