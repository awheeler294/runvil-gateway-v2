//! The rows of the cache sizes list (S-19.33, S-19.34), in the spec's
//! order, worked out from the environment (read through a closure, never
//! `std::env` directly), the home folder and the temporary folder. The only
//! look at the disk is the caller's own check for matplotlib's
//! `<home>\.matplotlib`, which judges a folder before touching it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::ask::Asked;
use super::hf::hf_rows;
use crate::settings::protected::is_at_or_inside;

/// The variables naming cache folders or the folders the usual places are
/// made from (S-19.33). The test safeguard checks each one that is set
/// (R-41.3), and the test harness passes none on.
pub(crate) const VARIABLES: &[&str] = &[
    "UV_CACHE_DIR",
    "PIP_CACHE_DIR",
    "npm_config_cache",
    "NPM_CONFIG_CACHE",
    "BUN_INSTALL_CACHE_DIR",
    "TORCHINDUCTOR_CACHE_DIR",
    "TORCH_EXTENSIONS_DIR",
    "TRITON_CACHE_DIR",
    "CUDA_CACHE_PATH",
    "NUMBA_CACHE_DIR",
    "MPLCONFIGDIR",
    "VLLM_CACHE_ROOT",
    "HF_XET_CACHE",
    "HF_ASSETS_CACHE",
    "HF_DATASETS_CACHE",
    "HF_HOME",
    "LOCALAPPDATA",
    "APPDATA",
    "XDG_CACHE_HOME",
];

/// The Hugging Face rows, the only ones with a breakdown (S-19.37).
pub(crate) const HF_KEYS: [&str; 4] = ["hf_xet", "hf_assets", "hf_datasets", "hf_hub"];

/// Every row's key, in [`rows`]' order: what `POST /admin/caches/clear`
/// may name (S-19.38).
pub(crate) const KEYS: [&str; 19] = [
    "uv",
    "pip",
    "npm",
    "bun",
    "torch_inductor",
    "torch_extensions",
    "triton",
    "cuda",
    "numba",
    "matplotlib",
    "vllm",
    "hf_xet",
    "hf_assets",
    "hf_datasets",
    "hf_hub",
    "gateway_models",
    "gateway_runtime",
    "gateway_llama_cpp",
    "gateway_logs",
];

/// The system the usual folders are worked out for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Os {
    /// Windows.
    Windows,
    /// macOS.
    Mac,
    /// Linux and the others.
    Other,
}

impl Os {
    /// The system this build runs on.
    pub(crate) const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Other
        }
    }
}

/// Whose a row is, which decides `clearable` and `blocked_reason`
/// (S-19.36).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    /// Another program's cache.
    Other,
    /// A Hugging Face row.
    HuggingFace,
    /// One of the program's own caches (`gateway_runtime`, `gateway_models`).
    OwnCache,
    /// One of the program's own folders that is never cleared, with why.
    OwnKept(&'static str),
}

impl Owner {
    /// Whether the row is one of the program's own (S-19.34).
    pub(crate) const fn is_own(self) -> bool {
        matches!(self, Self::OwnCache | Self::OwnKept(_))
    }
}

/// One row, before it is measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    /// Its `key`.
    pub(crate) key: &'static str,
    /// Its `group`.
    pub(crate) group: &'static str,
    /// Whether it is only cleared when named.
    pub(crate) opt_in: bool,
    /// Its own folders, in order.
    pub(crate) folders: Vec<PathBuf>,
    /// For the Hugging Face rows, the same folder in every known Hugging
    /// Face home (S-19.35); empty for the others.
    pub(crate) also: Vec<PathBuf>,
    /// Whose it is.
    pub(crate) owner: Owner,
    /// Whether only matplotlib's own entries count (its folder also holds
    /// settings).
    pub(crate) patterns: bool,
}

/// The program's own folders (S-2.16).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Own {
    /// `<home>/.runvil`.
    pub(crate) state: PathBuf,
    /// `<home>/.runvil/runtime`.
    pub(crate) runtime: PathBuf,
    /// The models folder.
    pub(crate) models: PathBuf,
    /// `<cache_dir>/llama.cpp`.
    pub(crate) llama: PathBuf,
    /// `<home>/.runvil/logs`.
    pub(crate) logs: PathBuf,
    /// The settings file (C-12.1), whose companions sit beside it (S-2.1):
    /// never cleared (S-19.34).
    pub(crate) settings: PathBuf,
}

impl Own {
    /// Every folder of S-2.16's table: the state folder, `run`, `logs`,
    /// `runtime`, the models folder, and `llama.cpp`, `whisper.cpp` and
    /// `engines` in the cache folder.
    pub(crate) fn all(&self) -> Vec<PathBuf> {
        let cache_dir = self.llama.parent().unwrap_or(Path::new(""));
        vec![
            self.state.clone(),
            self.state.join("run"),
            self.logs.clone(),
            self.runtime.clone(),
            self.models.clone(),
            self.llama.clone(),
            cache_dir.join("whisper.cpp"),
            cache_dir.join("engines"),
        ]
    }
}

/// What the rows are worked out from.
pub(crate) struct Env<'a> {
    /// The environment's variables.
    pub(crate) var: &'a dyn Fn(&str) -> Option<OsString>,
    /// The home folder.
    pub(crate) home: &'a Path,
    /// The computer's temporary folder.
    pub(crate) temp: &'a Path,
    /// The system.
    pub(crate) os: Os,
    /// The Hugging Face cache in use (S-2.17).
    pub(crate) hf_cache: &'a Path,
    /// Whether `[hf] cache_dir` places it.
    pub(crate) hf_setting: bool,
    /// The cache's earlier locations (S-2.17's `hf-cache-history.toml`).
    pub(crate) earlier: &'a [PathBuf],
    /// The program's own folders.
    pub(crate) own: &'a Own,
    /// What pip and npm answered (S-19.48).
    pub(crate) asked: &'a Asked,
    /// Whether a folder is there, judged before it is touched.
    pub(crate) is_folder: &'a dyn Fn(&Path) -> bool,
}

/// `a` and `b` are the same place, from their text (letter case ignored on
/// Windows).
pub(crate) fn same(a: &Path, b: &Path) -> bool {
    is_at_or_inside(a, b) && is_at_or_inside(b, a)
}

/// `folders` each once, in order.
pub(super) fn once(folders: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut kept: Vec<PathBuf> = Vec::new();
    for folder in folders {
        if !kept.iter().any(|known| same(known, &folder)) {
            kept.push(folder);
        }
    }
    kept
}

impl Env<'_> {
    /// The variable `name`, when set and not blank.
    pub(crate) fn set(&self, name: &str) -> Option<PathBuf> {
        (self.var)(name)
            .filter(|value| !value.to_string_lossy().trim().is_empty())
            .map(PathBuf::from)
    }

    /// `%LOCALAPPDATA%`, else `<home>\AppData\Local`.
    fn local_app_data(&self) -> PathBuf {
        self.set("LOCALAPPDATA")
            .unwrap_or_else(|| self.home.join("AppData").join("Local"))
    }

    /// `$XDG_CACHE_HOME`, else `<home>/.cache`.
    fn xdg_cache(&self) -> PathBuf {
        self.set("XDG_CACHE_HOME")
            .unwrap_or_else(|| self.home.join(".cache"))
    }

    /// "The usual cache folder for `name`" (S-19.33).
    fn usual(&self, name: &str) -> PathBuf {
        match self.os {
            Os::Windows => self.local_app_data().join(name).join("Cache"),
            Os::Mac => self.home.join("Library").join("Caches").join(name),
            Os::Other => self.xdg_cache().join(name),
        }
    }

    /// The variable `name`, else `usual`.
    pub(super) fn or(&self, name: &str, usual: impl FnOnce() -> PathBuf) -> PathBuf {
        self.set(name).unwrap_or_else(usual)
    }

    /// `HF_HOME`, else `<XDG cache>/huggingface`.
    pub(super) fn hf_base(&self) -> PathBuf {
        self.set("HF_HOME")
            .unwrap_or_else(|| self.xdg_cache().join("huggingface"))
    }

    /// The user's name for `torchinductor_<user>`: `USERNAME`, else `USER`,
    /// else `unknown_user`; `\ / : * ? " < > |` made `_`.
    fn user(&self) -> String {
        let name = self
            .set("USERNAME")
            .or_else(|| self.set("USER"))
            .map_or_else(
                || "unknown_user".to_owned(),
                |name| name.to_string_lossy().into_owned(),
            );
        name.chars()
            .map(|c| {
                if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    '_'
                } else {
                    c
                }
            })
            .collect()
    }
}

/// Every row, in S-19.33's order.
pub(crate) fn rows(env: &Env<'_>) -> Vec<Row> {
    let home = env.home;
    let windows = env.os == Os::Windows;
    let other = |key, group, folder: PathBuf| Row {
        key,
        group,
        opt_in: false,
        folders: vec![folder],
        also: Vec::new(),
        owner: Owner::Other,
        patterns: false,
    };
    let npm_base = env.asked.npm.clone().unwrap_or_else(|| {
        env.set("npm_config_cache")
            .or_else(|| env.set("NPM_CONFIG_CACHE"))
            .unwrap_or_else(|| {
                if windows {
                    env.local_app_data().join("npm-cache")
                } else {
                    home.join(".npm")
                }
            })
    });
    let mut npm = other("npm", "packages", npm_base.join("_cacache"));
    npm.folders.push(npm_base.join("_npx"));
    let mut matplotlib = other("matplotlib", "compile", matplotlib_folder(env));
    matplotlib.patterns = env.set("MPLCONFIGDIR").is_some() || env.os != Os::Other;
    let mut rows = vec![
        other("uv", "packages", env.or("UV_CACHE_DIR", || env.usual("uv"))),
        other(
            "pip",
            "packages",
            env.asked
                .pip
                .clone()
                .unwrap_or_else(|| env.or("PIP_CACHE_DIR", || env.usual("pip"))),
        ),
        npm,
        other(
            "bun",
            "packages",
            env.or("BUN_INSTALL_CACHE_DIR", || {
                home.join(".bun").join("install").join("cache")
            }),
        ),
        other(
            "torch_inductor",
            "compile",
            env.or("TORCHINDUCTOR_CACHE_DIR", || {
                env.temp.join(format!("torchinductor_{}", env.user()))
            }),
        ),
        other(
            "torch_extensions",
            "compile",
            env.or("TORCH_EXTENSIONS_DIR", || {
                if windows {
                    env.local_app_data()
                        .join("torch_extensions")
                        .join("torch_extensions")
                        .join("Cache")
                } else {
                    env.usual("torch_extensions")
                }
            }),
        ),
        other(
            "triton",
            "compile",
            env.or("TRITON_CACHE_DIR", || home.join(".triton").join("cache")),
        ),
        other("cuda", "compile", env.or("CUDA_CACHE_PATH", || cuda(env))),
        other(
            "numba",
            "compile",
            env.or("NUMBA_CACHE_DIR", || env.usual("numba")),
        ),
        matplotlib,
        other(
            "vllm",
            "compile",
            env.or("VLLM_CACHE_ROOT", || env.xdg_cache().join("vllm")),
        ),
    ];
    rows.extend(hf_rows(env));
    rows.extend(own_rows(env.own));
    rows
}

/// matplotlib's folder (S-19.33): `MPLCONFIGDIR`; on Windows
/// `<home>\.matplotlib` when it is there, else `<LOCALAPPDATA>\matplotlib`
/// when that variable is set, else `<home>\.matplotlib`; on macOS
/// `<home>/.matplotlib`; elsewhere `<XDG cache>/matplotlib`.
fn matplotlib_folder(env: &Env<'_>) -> PathBuf {
    let dot = env.home.join(".matplotlib");
    env.set("MPLCONFIGDIR").unwrap_or_else(|| match env.os {
        Os::Windows if (env.is_folder)(&dot) => dot,
        Os::Windows => env
            .set("LOCALAPPDATA")
            .map_or(dot, |local| local.join("matplotlib")),
        Os::Mac => dot,
        Os::Other => env.xdg_cache().join("matplotlib"),
    })
}

/// CUDA's usual folder (S-19.33).
fn cuda(env: &Env<'_>) -> PathBuf {
    let home = env.home;
    match env.os {
        Os::Windows => env
            .set("APPDATA")
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
            .join("NVIDIA")
            .join("ComputeCache"),
        Os::Mac => home
            .join("Library")
            .join("Application Support")
            .join("NVIDIA")
            .join("ComputeCache"),
        Os::Other => home.join(".nv").join("ComputeCache"),
    }
}

/// The program's own four rows (S-19.34).
fn own_rows(own: &Own) -> Vec<Row> {
    let row = |key, opt_in, folder: &PathBuf, owner| Row {
        key,
        group: "gateway",
        opt_in,
        folders: vec![folder.clone()],
        also: Vec::new(),
        owner,
        patterns: false,
    };
    vec![
        row("gateway_models", true, &own.models, Owner::OwnCache),
        row("gateway_runtime", false, &own.runtime, Owner::OwnCache),
        row(
            "gateway_llama_cpp",
            true,
            &own.llama,
            Owner::OwnKept("The Gateway never clears its llama.cpp install."),
        ),
        row(
            "gateway_logs",
            true,
            &own.logs,
            Owner::OwnKept("The Gateway never clears its logs."),
        ),
    ]
}

#[cfg(test)]
#[path = "rows-tests.rs"]
mod tests;
