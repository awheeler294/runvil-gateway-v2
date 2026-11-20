//! Every folder and file the Gateway uses, worked out from its environment.
//!
//! The MVP layout (PLAN.md, the owner's decision 1): the settings, llama.cpp
//! and models live in `<home>/.runvil/gateway-v2`; only the discovery file and
//! the two locks in `<home>/.runvil/run` (C-1.1 to C-3.4) and
//! `<home>/.runvil/logs/gateway.log` (C-12.5) are at the contract's places.
//! The Hugging Face cache is read only (S-2.17).
//!
//! Files made inside a listed folder (rotated logs, a discovery file before
//! it is renamed into place) are worked out here too, so the safeguard's
//! check of their folder covers them.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

/// The variable that names the home folder (C-1.1).
pub(crate) const HOME_VARIABLE: &str = if cfg!(windows) { "USERPROFILE" } else { "HOME" };

/// One place the Gateway would use: what it is, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(debug_assertions),
    expect(dead_code, reason = "only the test safeguard lists the places")
)]
pub(crate) struct Place {
    /// What the place is, in words, for messages.
    pub(crate) name: &'static str,
    /// Where it is, as worked out from the environment.
    pub(crate) path: PathBuf,
}

/// Every folder and file the Gateway uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Places {
    /// `<home>`, from `USERPROFILE` (`HOME` elsewhere).
    pub(crate) home: PathBuf,
    /// `<home>/.runvil`, the state folder (C-1.1).
    pub(crate) state_dir: PathBuf,
    /// `<home>/.runvil/run`, the run folder (C-1.1).
    pub(crate) run_dir: PathBuf,
    /// `<run>/gateway.json` (C-1.2).
    pub(crate) discovery_file: PathBuf,
    /// `<run>/gateway.instance.lock` (C-3.3).
    pub(crate) instance_lock: PathBuf,
    /// `<run>/gateway.json.lock` (C-3.4).
    pub(crate) launch_lock: PathBuf,
    /// `<home>/.runvil/logs` (C-12.5).
    pub(crate) logs_dir: PathBuf,
    /// `<home>/.runvil/logs/gateway.log` (C-12.5).
    pub(crate) log_file: PathBuf,
    /// `<home>/.runvil/gateway-v2`, the MVP's own folder.
    pub(crate) own_dir: PathBuf,
    /// `<own>/settings.toml`, the MVP settings file.
    pub(crate) settings_file: PathBuf,
    /// `<own>/llama.cpp`, the llama.cpp install (S-13).
    pub(crate) llama_dir: PathBuf,
    /// `<own>/models`, the models folder.
    pub(crate) models_dir: PathBuf,
    /// `<own>/logs`, the model servers' log files (S-1.12; PLAN.md, the
    /// owner's sprint-1 answer on the runtime folder).
    pub(crate) model_logs_dir: PathBuf,
    /// `<own>/runtime`, the MVP's runtime folder (PLAN.md, the owner's
    /// sprint-1 answer); saved conversations go to its `llama-slots`
    /// (S-11.11).
    pub(crate) runtime_dir: PathBuf,
    /// The Hugging Face cache (S-2.17): `HF_HUB_CACHE`, else
    /// `<HF_HOME>/hub`, else `<home>/.cache/huggingface/hub`.
    pub(crate) hf_cache: PathBuf,
}

/// The environment does not say where the home folder is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoHome;

impl fmt::Display for NoHome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the home folder is unknown: the {HOME_VARIABLE} environment variable is not set"
        )
    }
}

impl Places {
    /// Works out every place from the environment, read through `var`.
    ///
    /// An empty variable counts as not set.
    pub(crate) fn from_env(var: impl Fn(&str) -> Option<OsString>) -> Result<Self, NoHome> {
        let set = |name: &str| {
            var(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let home = set(HOME_VARIABLE).ok_or(NoHome)?;
        let state_dir = home.join(".runvil");
        let run_dir = state_dir.join("run");
        let logs_dir = state_dir.join("logs");
        let own_dir = state_dir.join("gateway-v2");
        let hf_cache = set("HF_HUB_CACHE")
            .or_else(|| set("HF_HOME").map(|hf_home| hf_home.join("hub")))
            .unwrap_or_else(|| home.join(".cache").join("huggingface").join("hub"));
        Ok(Self {
            discovery_file: run_dir.join("gateway.json"),
            instance_lock: run_dir.join("gateway.instance.lock"),
            launch_lock: run_dir.join("gateway.json.lock"),
            log_file: logs_dir.join("gateway.log"),
            settings_file: own_dir.join("settings.toml"),
            llama_dir: own_dir.join("llama.cpp"),
            models_dir: own_dir.join("models"),
            model_logs_dir: own_dir.join("logs"),
            runtime_dir: own_dir.join("runtime"),
            home,
            state_dir,
            run_dir,
            logs_dir,
            own_dir,
            hf_cache,
        })
    }

    /// `gateway.log.<n>`, the log of the `n`-th previous run (S-21.1), in
    /// the logs folder.
    pub(crate) fn rotated_log(&self, n: usize) -> PathBuf {
        self.logs_dir.join(format!("gateway.log.{n}"))
    }

    /// `gateway.json.<pid>-<counter>.rv-tmp`, a new discovery file before it
    /// is renamed into place (C-1.3), in the run folder.
    pub(crate) fn discovery_temp(&self, pid: u32, counter: u64) -> PathBuf {
        self.run_dir
            .join(format!("gateway.json.{pid}-{counter}.rv-tmp"))
    }

    /// `settings.toml.<pid>.rv-tmp`, a first-run settings file before it is
    /// linked into place, in the Gateway v2 folder.
    pub(crate) fn settings_temp(&self, pid: u32) -> PathBuf {
        self.own_dir.join(format!("settings.toml.{pid}.rv-tmp"))
    }

    /// `llama.cpp.<purpose>`, one of the llama.cpp install's three working
    /// folders beside it (S-13.2): `download`, `staging` or `rollback`, in
    /// the Gateway v2 folder.
    pub(crate) fn llama_work_dir(&self, purpose: &str) -> PathBuf {
        self.own_dir.join(format!("llama.cpp.{purpose}"))
    }

    /// `test-opened-urls.txt`, where test builds record each URL they would
    /// have opened in a browser instead of opening it (C-3.5, C-3.6), in
    /// the Gateway v2 folder.
    #[cfg(debug_assertions)]
    pub(crate) fn opened_urls(&self) -> PathBuf {
        self.own_dir.join("test-opened-urls.txt")
    }

    /// Every place, named, in a fixed order.
    #[cfg_attr(
        not(debug_assertions),
        expect(dead_code, reason = "only the test safeguard lists the places")
    )]
    pub(crate) fn all(&self) -> Vec<Place> {
        let place = |name, path: &PathBuf| Place {
            name,
            path: path.clone(),
        };
        vec![
            place("home folder", &self.home),
            place("state folder", &self.state_dir),
            place("run folder", &self.run_dir),
            place("discovery file", &self.discovery_file),
            place("instance lock", &self.instance_lock),
            place("launch lock", &self.launch_lock),
            place("logs folder", &self.logs_dir),
            place("log file", &self.log_file),
            place("Gateway v2 folder", &self.own_dir),
            place("settings file", &self.settings_file),
            place("llama.cpp folder", &self.llama_dir),
            place("models folder", &self.models_dir),
            place("model server logs folder", &self.model_logs_dir),
            place("runtime folder", &self.runtime_dir),
            place("Hugging Face cache", &self.hf_cache),
        ]
    }
}

#[cfg(test)]
#[path = "places-tests.rs"]
mod tests;
