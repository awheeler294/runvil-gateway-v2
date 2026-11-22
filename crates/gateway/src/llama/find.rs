//! Where the model server program is looked for (S-13.1).
//!
//! The first of these that applies wins: `[local] llama_server_path`;
//! `RUNVIL_LLAMA_SERVER`; the program's own llama.cpp install, by its record
//! (S-13.2); each folder on `PATH`, in order. A setting or variable that
//! finds nothing is an error, with no fallback.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::record;
use crate::settings::{is_network_path, network_path_problem};

/// The program's name: `llama-server.exe` on Windows, `llama-server`
/// elsewhere.
pub(crate) const PROGRAM: &str = if cfg!(windows) {
    "llama-server.exe"
} else {
    "llama-server"
};

/// The reason local models are unavailable when nothing at all is found.
pub(crate) const NOTHING_FOUND: &str = "could not find llama-server: set [local] llama_server_path in gateway.toml or the RUNVIL_LLAMA_SERVER environment variable";

/// Where the program in use came from (S-13.22's names).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    /// `[local] llama_server_path`.
    ConfigFile,
    /// `RUNVIL_LLAMA_SERVER`.
    Env,
    /// The program's own llama.cpp install.
    Own,
    /// A folder on `PATH`.
    Path,
}

/// What the look found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Found {
    /// The program, and where it came from.
    Program(PathBuf, Source),
    /// The setting or the variable names nothing usable: the reason.
    Error(String),
    /// Nothing at all.
    Nothing,
}

impl Found {
    /// Why local models are unavailable, when they are.
    pub(crate) fn reason(&self) -> Option<&str> {
        match self {
            Self::Program(..) => None,
            Self::Error(reason) => Some(reason),
            Self::Nothing => Some(NOTHING_FOUND),
        }
    }
}

/// What the look reads.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lookup<'a> {
    /// `[local] llama_server_path`.
    pub(crate) setting: Option<&'a Path>,
    /// `RUNVIL_LLAMA_SERVER`; empty counts as not set.
    pub(crate) variable: Option<&'a OsStr>,
    /// The program's own llama.cpp folder.
    pub(crate) own_dir: &'a Path,
    /// `PATH`.
    pub(crate) path: Option<&'a OsStr>,
}

/// Whether `place` may be looked at on disk: not another computer or a
/// device (S-2.18, a mapped network drive included) and not a drive letter
/// with no device now (a network drive not connected, which looking at
/// would reconnect). Such a place is simply not there.
fn may_look(place: &Path) -> bool {
    !is_network_path(&place.to_string_lossy())
        && !crate::library::browse::drives::without_device(place)
}

/// Looks for the program as S-13.1 says.
pub(crate) fn find(lookup: &Lookup<'_>) -> Found {
    if let Some(setting) = lookup.setting {
        return if may_look(setting) && setting.is_file() {
            Found::Program(setting.to_path_buf(), Source::ConfigFile)
        } else {
            Found::Error(format!(
                "local.llama_server_path is set to {} but no file is there",
                setting.display()
            ))
        };
    }
    if let Some(variable) = lookup.variable.filter(|value| !value.is_empty()) {
        return from_variable(Path::new(variable));
    }
    if let Some(program) = record::read(lookup.own_dir)
        .and_then(|record| record.program_in(lookup.own_dir))
        .filter(|program| program.is_file())
    {
        return Found::Program(program, Source::Own);
    }
    lookup
        .path
        .into_iter()
        .flat_map(std::env::split_paths)
        .filter(|folder| !folder.as_os_str().is_empty() && may_look(folder))
        .map(|folder| folder.join(PROGRAM))
        .find(|program| program.is_file())
        .map_or(Found::Nothing, |program| {
            Found::Program(program, Source::Path)
        })
}

/// `RUNVIL_LLAMA_SERVER`: a file, or a folder searched in `<dir>/`,
/// `<dir>/build/bin/` and `<dir>/build/bin/Release/`.
fn from_variable(named: &Path) -> Found {
    if is_network_path(&named.to_string_lossy()) {
        return Found::Error(network_path_problem("RUNVIL_LLAMA_SERVER", named));
    }
    if !may_look(named) {
        return Found::Error(format!(
            "RUNVIL_LLAMA_SERVER is set to {} but no llama-server is there",
            named.display()
        ));
    }
    if named.is_file() {
        return Found::Program(named.to_path_buf(), Source::Env);
    }
    let bin = named.join("build").join("bin");
    [named.to_path_buf(), bin.clone(), bin.join("Release")]
        .into_iter()
        .map(|folder| folder.join(PROGRAM))
        .find(|program| program.is_file())
        .map_or_else(
            || {
                Found::Error(format!(
                    "RUNVIL_LLAMA_SERVER is set to {} but no llama-server is there",
                    named.display()
                ))
            },
            |program| Found::Program(program, Source::Env),
        )
}

#[cfg(test)]
#[path = "find-tests.rs"]
mod tests;
