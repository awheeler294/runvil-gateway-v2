//! The settings that place the program's folders (S-2.16, S-2.23) and the
//! Hugging Face cache (S-2.17, S-2.25): `[local] cache_dir`, `[local]
//! model_storage_dir` and `[hf] cache_dir`.
//!
//! Each is read as written; blank counts as left out. A leading `~` is the
//! home folder (S-2.17, S-2.18). A network or device path is refused from
//! the text alone (S-2.18), and so is a path that is not absolute
//! (OVERNIGHT-DECISIONS.md 84).

use std::path::{Path, PathBuf};

use crate::startup::places::Placed;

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
            } else if !is_absolute(&value) {
                problems.push(format!("{setting} ({value}) must be an absolute path"));
            }
            Some(value)
        };
        Self {
            cache_dir: check("local.cache_dir", cache_dir),
            model_storage_dir: check("local.model_storage_dir", model_storage_dir),
            hf_cache: check("hf.cache_dir", hf_cache),
        }
    }

    /// Where they lead, with `~` read as `home`.
    pub(crate) fn placed(&self, home: &Path) -> Placed {
        let at = |value: &Option<String>| value.as_deref().map(|text| expand(text, home));
        Placed {
            cache_dir: at(&self.cache_dir),
            model_storage_dir: at(&self.model_storage_dir),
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
        let placed = folders.placed(Path::new("home"));
        assert_eq!(placed.cache_dir, Some(Path::new("home").join("cache")));
        assert_eq!(placed.model_storage_dir, None);
        assert_eq!(placed.hf_cache, Some(Path::new("home").to_path_buf()));
    }

    #[test]
    fn s2_16_a_relative_folder_is_a_problem() {
        let mut problems = Vec::new();
        Folders::checked(Some("models".to_owned()), None, None, &mut problems);
        assert_eq!(
            problems,
            ["local.cache_dir (models) must be an absolute path"]
        );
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
