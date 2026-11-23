//! The Hugging Face cache's report in `GET /admin/config` (S-2.17):
//! `home_dir`, `hub_dir`, `xet_dir` and `set_by` are worked out at
//! start-up; `exists`, `writable` and `free_bytes` each time it is asked.
//! Nothing is written to find out, and a cache on another computer, a
//! device, in another app's private folder, a system folder or a
//! credential folder is never looked at (S-2.18, S-2.19).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;

/// The variables that place the cache when the file leaves it out (S-2.2).
const HUB: &str = "HF_HUB_CACHE";
/// See [`HUB`].
const HOME: &str = "HF_HOME";

/// The cache's places, as worked out at start-up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Places {
    /// The folder above the cache, or the cache itself.
    home_dir: PathBuf,
    /// The cache folder.
    hub_dir: PathBuf,
    /// The Xet cache.
    xet_dir: PathBuf,
    /// The variable that decides the cache, if one does.
    set_by: Option<&'static str>,
}

/// The report (S-2.17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "HfCacheReport")]
pub(crate) struct Report {
    /// The folder above the cache when the cache's own folder is named
    /// `hub` (any letter case), else the cache folder; `HF_HOME` when that
    /// variable decides.
    home_dir: String,
    /// The cache folder.
    hub_dir: String,
    /// `HF_XET_CACHE`, else `<HF_HOME or <home>/.cache/huggingface>/xet`
    /// when `HF_HUB_CACHE` decides, else `<home_dir>/xet`.
    xet_dir: String,
    /// Whether `home_dir` is a folder.
    exists: bool,
    /// Whether it exists and is not marked read-only.
    writable: bool,
    /// The free space on its drive; null when it does not exist.
    free_bytes: Option<u64>,
    /// The environment variable that decides the cache, or null.
    set_by: Option<String>,
}

/// Which variable decides the cache, read through `var` (empty counts as
/// not set): none when the file names it.
pub(crate) fn set_by(
    from_file: bool,
    var: &dyn Fn(&str) -> Option<String>,
) -> Option<&'static str> {
    if from_file {
        return None;
    }
    [HUB, HOME]
        .into_iter()
        .find(|name| var(name).is_some_and(|value| !value.is_empty()))
}

impl Places {
    /// The places of the cache `hub_dir` in effect, for the home folder
    /// `home`; `from_file` says whether the settings file names it.
    pub(crate) fn at_start(
        hub_dir: &Path,
        home: &Path,
        from_file: bool,
        var: &dyn Fn(&str) -> Option<String>,
    ) -> Self {
        let set = |name: &str| {
            var(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let set_by = set_by(from_file, var);
        let home_dir = match (set_by, set(HOME)) {
            (Some(HOME), Some(hf_home)) => hf_home,
            _ if hub_dir
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("hub")) =>
            {
                hub_dir
                    .parent()
                    .map_or_else(|| hub_dir.to_path_buf(), Path::to_path_buf)
            }
            _ => hub_dir.to_path_buf(),
        };
        let xet_dir = set("HF_XET_CACHE").unwrap_or_else(|| {
            if set_by == Some(HUB) {
                set(HOME)
                    .unwrap_or_else(|| home.join(".cache").join("huggingface"))
                    .join("xet")
            } else {
                home_dir.join("xet")
            }
        });
        Self {
            home_dir,
            hub_dir: hub_dir.to_path_buf(),
            xet_dir,
            set_by,
        }
    }

    /// The report now, the system's variables read through `var` for the
    /// system folders.
    pub(crate) fn report(&self, var: &dyn Fn(&str) -> Option<OsString>) -> Report {
        use crate::library::disk::hf_cache::readable;
        let may_look = readable(&self.hub_dir, var) && readable(&self.home_dir, var);
        let exists = may_look && self.home_dir.is_dir();
        let writable = exists
            && std::fs::metadata(&self.home_dir)
                .is_ok_and(|metadata| !metadata.permissions().readonly());
        Report {
            home_dir: text(&self.home_dir),
            hub_dir: text(&self.hub_dir),
            xet_dir: text(&self.xet_dir),
            exists,
            writable,
            free_bytes: if exists {
                crate::system::free_space(&self.home_dir)
            } else {
                None
            },
            set_by: self.set_by.map(str::to_owned),
        }
    }
}

/// `path` as text.
pub(crate) fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "hf_cache-tests.rs"]
mod tests;
