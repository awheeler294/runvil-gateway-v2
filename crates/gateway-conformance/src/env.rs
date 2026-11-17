//! The environment a Gateway under test gets.
//!
//! It starts from nothing: only a few system variables Windows programs need
//! are kept from the test's own environment, every folder variable points
//! into the test folder, and nothing else is passed on. So the variables of
//! REQUIREMENTS R-42 (and any other that could lead to real files) are
//! cleared by construction.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::TestHome;

/// System variables kept from the test's environment.
const KEPT: &[&str] = &[
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "OS",
    "RUST_BACKTRACE",
];

/// Variables R-42 says are cleared for every test, with the other variables
/// that name real folders or programs. None is ever passed on unless a test
/// sets it with [`crate::GatewayCommand::env`].
pub const CLEARED: &[&str] = &[
    "RUNVIL_GATEWAY_URL",
    "RUNVIL_GATEWAY_API_KEY",
    "RUNVIL_GATEWAY_CONFIG",
    "RUNVIL_PROFILE",
    "RUNVIL_LLAMA_SERVER",
    "HF_TOKEN",
    "HF_TOKEN_PATH",
    "HF_HOME",
    "HF_HUB_CACHE",
    "HF_XET_CACHE",
    "HF_ASSETS_CACHE",
    "HUGGINGFACE_HUB_CACHE",
    "TRANSFORMERS_CACHE",
    "OLLAMA_MODELS",
    "HERMES_HOME",
    "HOMEDRIVE",
    "HOMEPATH",
];

/// The folder variables, each pointed into the test folder.
fn folder_variables(root: &Path, home: &Path) -> Vec<(&'static str, PathBuf)> {
    vec![
        ("USERPROFILE", home.to_path_buf()),
        ("HOME", home.to_path_buf()),
        ("TMP", root.to_path_buf()),
        ("TEMP", root.to_path_buf()),
        ("TMPDIR", root.to_path_buf()),
        ("LOCALAPPDATA", home.join("AppData").join("Local")),
        ("APPDATA", home.join("AppData").join("Roaming")),
        ("XDG_CONFIG_HOME", home.join(".config")),
        ("XDG_CACHE_HOME", home.join(".cache")),
        ("XDG_DATA_HOME", home.join(".local").join("share")),
        ("XDG_STATE_HOME", home.join(".local").join("state")),
    ]
}

/// A `PATH` holding only the system's own program folders.
fn system_path() -> OsString {
    match std::env::var_os("SystemRoot") {
        Some(root) => {
            let root = PathBuf::from(root);
            let mut path = root.join("System32").into_os_string();
            path.push(";");
            path.push(root);
            path
        }
        None => OsString::from("/usr/bin:/bin"),
    }
}

/// The whole environment for a Gateway started in `home`.
#[must_use]
pub fn gateway_environment(home: &TestHome) -> Vec<(OsString, OsString)> {
    let mut vars: Vec<(OsString, OsString)> = KEPT
        .iter()
        .filter_map(|name| std::env::var_os(name).map(|value| (OsString::from(name), value)))
        .collect();
    vars.push((OsString::from("PATH"), system_path()));
    for (name, path) in folder_variables(home.root(), &home.home()) {
        vars.push((OsString::from(name), path.into_os_string()));
    }
    vars
}
