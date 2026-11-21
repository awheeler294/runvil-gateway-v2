//! The settings that place the program's folders (S-2.16, S-2.23) and the
//! Hugging Face cache (S-2.17, S-2.25): `[local] cache_dir`, `[local]
//! model_storage_dir` and `[hf] cache_dir`.
//!
//! Each is read as written; blank counts as left out. A leading `~` is the
//! home folder (S-2.17, S-2.18). A network or device path is refused from
//! the text alone (S-2.18). A relative `[local]` folder is read from the
//! settings file's folder; a relative `[hf] cache_dir` is refused, as
//! S-2.17 says (OVERNIGHT-DECISIONS.md 84).

use std::path::{Component, Path, PathBuf};

use crate::startup::places::Placed;

/// The one folder setting that must be an absolute path (S-2.17).
const HF_CACHE: &str = "hf.cache_dir";

/// The three folder settings as written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Folders {
    /// `[local] cache_dir`.
    pub(crate) cache_dir: Option<String>,
    /// `[local] model_storage_dir`.
    pub(crate) model_storage_dir: Option<String>,
    /// `[hf] cache_dir`.
    pub(crate) hf_cache: Option<String>,
}

impl Folders {
    /// The settings as written, blank ones left out, adding a problem for
    /// each one refused.
    pub(crate) fn checked(
        cache_dir: Option<String>,
        model_storage_dir: Option<String>,
        hf_cache: Option<String>,
        problems: &mut Vec<String>,
    ) -> Self {
        let mut check = |setting: &str, value: Option<String>| {
            let value = value.filter(|text| !text.trim().is_empty())?;
            if super::is_network_path(&value) {
                problems.push(super::network_path_problem(setting, Path::new(&value)));
            } else if setting == HF_CACHE && !is_absolute(&value) {
                problems.push(format!("{setting} ({value}) must be an absolute path"));
            }
            Some(value)
        };
        Self {
            cache_dir: check("local.cache_dir", cache_dir),
            model_storage_dir: check("local.model_storage_dir", model_storage_dir),
            hf_cache: check(HF_CACHE, hf_cache),
        }
    }

    /// Where they lead, with `~` read as `home` and a relative `[local]`
    /// folder read from `settings_folder`, the settings file's folder.
    pub(crate) fn placed(&self, home: &Path, settings_folder: &Path) -> Placed {
        let at = |value: &Option<String>| value.as_deref().map(|text| expand(text, home));
        let local =
            |value: &Option<String>| at(value).map(|path| folded(&settings_folder.join(path)));
        Placed {
            cache_dir: local(&self.cache_dir),
            model_storage_dir: local(&self.model_storage_dir),
            hf_cache: at(&self.hf_cache),
        }
    }
}

/// `text` without surrounding spaces, its leading `~` (alone, or before a
/// `/` or `\`) read as `home`.
fn expand(text: &str, home: &Path) -> PathBuf {
    let text = text.trim();
    match text.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if rest.starts_with(['/', '\\']) => {
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(text),
    }
}

/// `path` with its `.` parts left out and each `..` taking away the part
/// before it, from the text alone (a `..` with no part before it is kept).
fn folded(path: &Path) -> PathBuf {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => match parts.last() {
                Some(Component::Normal(_)) => {
                    parts.pop();
                }
                Some(Component::RootDir) => {}
                _ => parts.push(part),
            },
            _ => parts.push(part),
        }
    }
    parts.iter().collect()
}

/// Whether `text` is an absolute path once a leading `~` is the home folder.
fn is_absolute(text: &str) -> bool {
    let text = text.trim();
    text == "~"
        || text.starts_with("~/")
        || text.starts_with("~\\")
        || Path::new(text).is_absolute()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::Folders;

    #[test]
    fn s2_16_tilde_is_the_home_folder_and_blank_is_left_out() {
        let mut problems = Vec::new();
        let folders = Folders::checked(
            Some("~/cache".to_owned()),
            Some("  ".to_owned()),
            Some("~".to_owned()),
            &mut problems,
        );
        assert!(problems.is_empty(), "{problems:?}");
        // An absolute home: `~` leads there, not into the settings folder.
        let home = std::env::temp_dir().join("home");
        let placed = folders.placed(&home, Path::new("base"));
        assert_eq!(placed.cache_dir, Some(home.join("cache")));
        assert_eq!(placed.model_storage_dir, None);
        assert_eq!(placed.hf_cache, Some(home));
    }

    #[test]
    fn s2_16_a_relative_folder_is_read_from_the_settings_file_s_folder() {
        let mut problems = Vec::new();
        let folders = Folders::checked(
            Some("cache".to_owned()),
            Some("../models".to_owned()),
            None,
            &mut problems,
        );
        assert!(problems.is_empty(), "{problems:?}");
        let base = std::env::temp_dir().join("settings-folder");
        let placed = folders.placed(Path::new("home"), &base);
        assert_eq!(placed.cache_dir, Some(base.join("cache")));
        // `..` is worked out from the text, so routes give a plain path.
        assert_eq!(
            placed.model_storage_dir,
            Some(std::env::temp_dir().join("models"))
        );
    }

    #[test]
    fn s2_16_a_relative_hugging_face_cache_is_a_problem() {
        let mut problems = Vec::new();
        Folders::checked(None, None, Some("hub".to_owned()), &mut problems);
        assert_eq!(problems, ["hf.cache_dir (hub) must be an absolute path"]);
    }

    #[cfg(windows)]
    #[test]
    fn s2_18_network_folders_are_problems() {
        let mut problems = Vec::new();
        Folders::checked(
            None,
            Some(r"\\server\share".to_owned()),
            Some("//server/hub".to_owned()),
            &mut problems,
        );
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(
            problems[0].starts_with(
                r"local.model_storage_dir (\\server\share) is a network or device path"
            )
        );
        assert!(problems[1].starts_with("hf.cache_dir (//server/hub) is a network"));
    }
}
