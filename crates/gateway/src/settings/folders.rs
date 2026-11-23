//! The settings that place the program's folders (S-2.16, S-2.23), the
//! Hugging Face cache (S-2.17, S-2.25) and the scan folders (S-19.15):
//! `[local] cache_dir`, `[local] model_storage_dir`, `[hf] cache_dir` and
//! `[local] scan_dirs`.
//!
//! Each is read as written; blank counts as left out. A leading `~` is the
//! home folder (S-2.17, S-2.18). A network or device path is refused from
//! the text alone (S-2.18), and so is a path inside another app's private
//! folder (S-2.19), judged after `.` and `..` are worked out. A relative
//! `[local]` folder is read from the settings file's folder; a relative
//! `[hf] cache_dir` is refused, as S-2.17 says (OVERNIGHT-DECISIONS.md 84).
//! A scan folder is checked by [`super::scan_dirs`]; a relative one is
//! read from the settings file's folder too (OVERNIGHT-DECISIONS.md 229).

use std::path::{Path, PathBuf};

use super::problem::{Place, Problems};
use super::protected::{self, folded};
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
    /// `[local] scan_dirs`' folders as written, in order.
    pub(crate) scan_dirs: Vec<String>,
    /// Each scan folder's `subfolders` switch, in the same order.
    pub(crate) scan_subfolders: Vec<bool>,
}

impl Folders {
    /// The settings as written, blank ones left out, adding a problem for
    /// each one refused.
    pub(crate) fn checked(
        cache_dir: Option<String>,
        model_storage_dir: Option<String>,
        hf_cache: Option<String>,
        scan_dirs: Option<&toml::Value>,
        problems: &mut Problems,
    ) -> Self {
        let mut check = |setting: &str, value: Option<String>| {
            let value = value.filter(|text| !text.trim().is_empty())?;
            let mut add = |problem: String| problems.at(Place::setting(setting), problem);
            if super::is_network_path(&value) {
                add(super::network_path_problem(setting, Path::new(&value)));
            } else if setting != HF_CACHE
                && crate::library::browse::drives::without_device(Path::new(value.trim()))
            {
                // The Gateway writes into these folders: on a drive letter
                // with no device now (a network drive not connected) it
                // would have to touch it, so start-up stops (the cache is
                // only read, and never is there).
                add(format!("{setting} ({value}): Path does not exist"));
            } else if setting == HF_CACHE && !is_absolute(&value) {
                add(format!("{setting} ({value}) must be an absolute path"));
            } else if protected::is_private(Path::new(value.trim())) {
                add(protected::private_problem(setting, &value));
            }
            Some(value)
        };
        let cache_dir = check("local.cache_dir", cache_dir);
        let model_storage_dir = check("local.model_storage_dir", model_storage_dir);
        let hf_cache = check(HF_CACHE, hf_cache);
        let (scan_dirs, scan_subfolders) = super::scan_dirs::with_subfolders(scan_dirs, problems)
            .into_iter()
            .unzip();
        Self {
            cache_dir,
            model_storage_dir,
            hf_cache,
            scan_dirs,
            scan_subfolders,
        }
    }

    /// Where they lead, with `~` read as `home` and a relative `[local]`
    /// folder (a scan folder too) read from `settings_folder`, the settings
    /// file's folder.
    pub(crate) fn placed(&self, home: &Path, settings_folder: &Path) -> Placed {
        let at = |value: &Option<String>| value.as_deref().map(|text| expand(text, home));
        let local =
            |value: &Option<String>| at(value).map(|path| folded(&settings_folder.join(path)));
        Placed {
            cache_dir: local(&self.cache_dir),
            model_storage_dir: local(&self.model_storage_dir),
            hf_cache: at(&self.hf_cache),
            scan_dirs: self
                .scan_dirs
                .iter()
                .map(|text| folded(&settings_folder.join(expand(text, home))))
                .collect(),
        }
    }
}

/// `text` without surrounding spaces, its leading `~` (alone, or before a
/// `/` or `\`) read as `home`.
pub(super) fn expand(text: &str, home: &Path) -> PathBuf {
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
    use crate::settings::SettingsError;

    /// An absolute path on this system, from a drive-less one.
    fn absolute(path: &str) -> String {
        if cfg!(windows) {
            format!("C:{path}")
        } else {
            path.to_owned()
        }
    }

    /// The problems of a settings file holding `sections`.
    fn problems(sections: &str) -> Vec<String> {
        let text = format!("config-version = 0\n[server]\napi_key = \"k\"\n{sections}");
        match crate::settings::parse(Path::new("s.toml"), &text) {
            Err(SettingsError::Invalid { problems, .. }) => problems.messages(),
            other => panic!("expected problems, got {other:?}"),
        }
    }

    const PRIVATE: &str =
        "is inside another app's private folder, which the Gateway never reads or writes.";

    #[test]
    fn s2_16_cache_dir_inside_a_private_folder_is_an_invalid_configuration() {
        let cache = absolute("/x/.unsloth");
        let found = problems(&format!(
            "[local]\ncache_dir = \"{cache}\"\nmodel_storage_dir = \"~/.UNSLOTH/models\"\n"
        ));
        assert_eq!(
            found,
            [
                format!("local.cache_dir ({cache}) {PRIVATE}"),
                format!("local.model_storage_dir (~/.UNSLOTH/models) {PRIVATE}"),
            ]
        );
        // `..` is worked out first: this one leads out again.
        let away = absolute("/x/.unsloth/../models");
        let text = format!(
            "config-version = 0\n[server]\napi_key = \"k\"\n[local]\nmodel_storage_dir = \"{away}\"\n"
        );
        assert!(crate::settings::parse(Path::new("s.toml"), &text).is_ok());
    }

    #[test]
    fn s2_19_s13_1_the_hugging_face_cache_and_the_model_server_in_a_private_folder() {
        let hub = absolute("/y/.Unsloth/hub");
        let server = absolute("/y/.unsloth/llama.cpp/llama-server.exe");
        let found = problems(&format!(
            "[local]\nllama_server_path = \"{server}\"\n[hf]\ncache_dir = \"{hub}\"\n"
        ));
        assert_eq!(
            found,
            [
                format!("local.llama_server_path ({server}) {PRIVATE}"),
                format!("hf.cache_dir ({hub}) {PRIVATE}"),
            ]
        );
    }

    #[test]
    fn s2_16_tilde_is_the_home_folder_and_blank_is_left_out() {
        let mut problems = crate::settings::problem::Problems::default();
        let folders = Folders::checked(
            Some("~/cache".to_owned()),
            Some("  ".to_owned()),
            Some("~".to_owned()),
            None,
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
        let mut problems = crate::settings::problem::Problems::default();
        let folders = Folders::checked(
            Some("cache".to_owned()),
            Some("../models".to_owned()),
            None,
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
        let mut problems = crate::settings::problem::Problems::default();
        Folders::checked(None, None, Some("hub".to_owned()), None, &mut problems);
        assert_eq!(
            problems.messages(),
            ["hf.cache_dir (hub) must be an absolute path"]
        );
    }

    #[cfg(windows)]
    #[test]
    fn s2_18_network_folders_are_problems() {
        let mut problems = crate::settings::problem::Problems::default();
        Folders::checked(
            None,
            Some(r"\\server\share".to_owned()),
            Some("//server/hub".to_owned()),
            None,
            &mut problems,
        );
        assert_eq!(problems.len(), 2, "{problems:?}");
        let problems = problems.messages();
        assert!(
            problems[0].starts_with(
                r"local.model_storage_dir (\\server\share) is a network or device path"
            )
        );
        assert!(problems[1].starts_with("hf.cache_dir (//server/hub) is a network"));
    }
}
