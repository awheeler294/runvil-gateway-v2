//! llama.cpp: finding the model server program, installing the program's
//! own copy (S-13), and running model servers (S-1.7 to S-1.22).
//!
//! At start-up, after the Gateway is already answering, a background thread
//! repairs an interrupted install (S-13.15), looks for the program
//! (S-13.1) and, when nothing at all is found and the program's own
//! llama.cpp folder is missing or empty, installs llama.cpp by itself
//! (S-1.4, S-13.41).
//!
//! Once a start-up model's file is on the computer, its model server is
//! started and watched ([`load`], [`server`]): on a free loopback port
//! ([`port`]), with its output in its own log ([`output`]), tied to the
//! Gateway's lifetime ([`job`]). The models' states and the model list are
//! [`models`].
//!
//! The automatic install ([`automatic`]) takes the latest official
//! release (S-13.4) and the build for this computer's graphics hardware
//! (S-13.5 to S-13.7, S-13.17), checked against GitHub's published digest.
//! The install lives in the program's own llama.cpp folder (S-13.2), with
//! its working folders beside it. The install command (`--install-llama-cpp`,
//! [`command`]) runs the same install with the backend asked for or the
//! remembered choice ([`remember`]) and the large-download rule ([`size`]).
//! When the Gateway's own automatic Vulkan build crashes hard while a model
//! server starts, the start is replayed on the processor ([`fallback`]).
//!
//! The checks of a model's extra options ([`extra_args`], S-11.15) and of a
//! chat template given as text ([`template_check`], S-11.20) are plain
//! functions; [`crate::settings`] says when each applies.

mod automatic;
pub(crate) mod children;
pub(crate) mod choose;
pub(crate) mod command;
pub(crate) mod extra_args;
pub(crate) mod fallback;
pub(crate) mod fetch;
pub(crate) mod find;
pub(crate) mod github;
pub(crate) mod help;
pub(crate) mod identity;
pub(crate) mod install;
pub(crate) mod job;
pub(crate) mod links;
pub(crate) mod load;
pub(crate) mod loads;
pub(crate) mod manage;
pub(crate) mod memory;
pub(crate) mod models;
pub(crate) mod options;
pub(crate) mod output;
pub(crate) mod pick;
pub(crate) mod place;
pub(crate) mod port;
pub(crate) mod record;
pub(crate) mod remember;
mod routes;
#[cfg(test)]
pub(crate) mod scratch;
pub(crate) mod server;
pub(crate) mod size;
pub(crate) mod speed;
pub(crate) mod template;
pub(crate) mod template_check;
pub(crate) mod unpack;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use crate::progress::Progress;
use crate::startup::places::Places;
use crate::system::hardware;
use find::{Found, Lookup, Source};
use place::{Folders, Repair};

/// The environment the llama.cpp side reads.
#[derive(Debug, Clone, Default)]
pub(crate) struct Environment {
    /// `RUNVIL_LLAMA_SERVER`.
    pub(crate) llama_server: Option<OsString>,
    /// `PATH`.
    pub(crate) path: Option<OsString>,
    /// `RUNVIL_GITHUB_API_URL`.
    pub(crate) github_api: Option<String>,
    /// `GH_TOKEN`, else `GITHUB_TOKEN` (S-13.8).
    pub(crate) token: Option<String>,
    /// Where the graphics tools are (S-13.5).
    pub(crate) tools: hardware::Tools,
}

impl Environment {
    /// Reads the environment through `var`; empty counts as not set.
    pub(crate) fn from_env(var: impl Fn(&str) -> Option<OsString>) -> Self {
        let set = |name: &str| var(name).filter(|value| !value.is_empty());
        let text = |name: &str| set(name).and_then(|value| value.into_string().ok());
        Self {
            llama_server: set("RUNVIL_LLAMA_SERVER"),
            path: set("PATH"),
            github_api: text("RUNVIL_GITHUB_API_URL"),
            token: text("GH_TOKEN").or_else(|| text("GITHUB_TOKEN")),
            tools: hardware::Tools::from_env(&var),
        }
    }
}

impl Source {
    /// The source's name (S-13.22).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::ConfigFile => "config_file",
            Self::Env => "env",
            Self::Own => "own",
            Self::Path => "path",
        }
    }
}

/// The install folder and its working folders, from `places`.
pub(crate) fn folders(places: &Places) -> Folders {
    Folders {
        install: places.llama_dir.clone(),
        download: places.llama_work_dir("download"),
        staging: places.llama_work_dir("staging"),
        rollback: places.llama_work_dir("rollback"),
    }
}

/// What start-up step 8 (S-1.1) is handed once steps 6 and 7 have ended:
/// the model server program, or why there is none (S-1.4).
pub(crate) type Then = Box<dyn FnOnce(Result<PathBuf, String>) + Send>;

/// Starts the background work of start-up steps 6 and 7 (S-1.1): the
/// repair, the stop of leftover model servers (S-1.15), the removal of
/// leftover processor-only copies (S-1.16), the look for the
/// program and, when called for, the automatic install; then, on the same
/// thread, `then` (step 8). `setting` is `[local] llama_server_path`;
/// `record` is the record of running model servers (S-1.14); `manage`
/// learns where the program came from (S-13.22) and shows the automatic
/// install as the llama.cpp job (S-13.26).
pub(crate) fn start_up(
    places: &Places,
    setting: Option<PathBuf>,
    environment: Environment,
    (progress, record): (Progress, children::Record),
    manage: Arc<manage::Manage>,
    then: Then,
) {
    let folders = folders(places);
    let runtime = places.runtime_dir.clone();
    let started = thread::Builder::new()
        .name("start-up".to_owned())
        .spawn(move || {
            then(in_background(
                (&folders, &record, &manage, &runtime),
                setting.as_deref(),
                &environment,
                &progress,
            ));
        });
    if let Err(error) = started {
        tracing::error!("cannot start looking for llama-server: {error}");
    }
}

/// The work [`start_up`] starts: the program in use, or why there is none.
fn in_background(
    (folders, record, manage, runtime): (&Folders, &children::Record, &manage::Manage, &Path),
    setting: Option<&Path>,
    environment: &Environment,
    progress: &Progress,
) -> Result<PathBuf, String> {
    let repair = place::repair(folders);
    match &repair {
        Repair::Nothing => {}
        Repair::Restored => restored(folders),
        Repair::Failed(reason) => not_restored(folders, reason),
    }
    // Then step 6's stop of the model servers an earlier Gateway left
    // (S-1.15), and the removal of its processor-only copies (S-1.16).
    let stopped = record.stop_leftovers();
    fallback::leftovers::remove(runtime, stopped > 0);
    // And the saved conversations an earlier Gateway left (S-10.18).
    loads::saves::remove_leftovers(&runtime.join("llama-slots"));
    let found = look(folders, setting, environment);
    manage.found(source_of(&found, setting));
    if found != Found::Nothing {
        manage.look_ended();
        return program(found);
    }
    if let Some(refusal) = automatic_install_refusal(folders, &repair) {
        tracing::warn!("{refusal}; not installing llama.cpp automatically");
        manage.look_ended();
        return program(found);
    }
    tracing::info!("installing llama.cpp automatically: no llama-server found");
    let installed = automatic::automatic_install(folders, environment, progress, manage);
    // Only its own text: the speech load may be showing meanwhile
    // (OVERNIGHT-DECISIONS.md 195).
    progress.clear_if(|summary| install::is_install_text(&summary.text));
    match installed {
        Ok(_) => {
            let found = look(folders, setting, environment);
            manage.found(source_of(&found, setting));
            program(found)
        }
        Err(reason) => {
            tracing::error!("the automatic llama.cpp install failed: {reason}");
            Err(format!(
                "llama.cpp could not be installed automatically ({reason}); install it from the Settings page or with runvil-gateway --install-llama-cpp"
            ))
        }
    }
}

/// Where the program `found` came from (S-13.22): a setting or variable
/// that names nothing still decides, so it counts as that source; `None`
/// when nothing at all was found.
fn source_of(found: &Found, setting: Option<&Path>) -> Option<Source> {
    match found {
        Found::Program(_, source) => Some(*source),
        Found::Error(_) if setting.is_some() => Some(Source::ConfigFile),
        Found::Error(_) => Some(Source::Env),
        Found::Nothing => None,
    }
}

/// The program `found`, or why there is none (S-1.4).
fn program(found: Found) -> Result<PathBuf, String> {
    match found {
        Found::Program(program, _) => Ok(program),
        other => Err(other.reason().unwrap_or(find::NOTHING_FOUND).to_owned()),
    }
}

/// Why the automatic install must not run, if it must not: it never
/// replaces or deletes a build (S-13.20), so it runs only into a missing or
/// empty install folder, and not while an earlier build waits in the
/// rollback folder because putting it back failed (S-13.15).
fn automatic_install_refusal(folders: &Folders, repair: &Repair) -> Option<String> {
    if matches!(repair, Repair::Failed(_)) || record::read(&folders.rollback).is_some() {
        return Some(format!(
            "an earlier llama.cpp install in {} could not be put back",
            folders.rollback.display()
        ));
    }
    if is_empty(&folders.install) {
        return None;
    }
    Some(if record::read(&folders.install).is_some() {
        format!(
            "the llama.cpp install in {} is incomplete: its record names a program that is not there",
            folders.install.display()
        )
    } else {
        format!(
            "{} holds files that are not the Gateway's own llama.cpp install",
            folders.install.display()
        )
    })
}

/// Looks for the program (S-13.1) and logs what was found (S-1.4).
fn look(folders: &Folders, setting: Option<&Path>, environment: &Environment) -> Found {
    let found = find::find(&Lookup {
        setting,
        variable: environment.llama_server.as_deref(),
        own_dir: &folders.install,
        path: environment.path.as_deref(),
    });
    match &found {
        Found::Program(program, source) => {
            tracing::info!("using llama-server at {}", program.display());
            tracing::debug!("llama-server source: {}", source.name());
        }
        Found::Error(_) | Found::Nothing => {
            let reason = found.reason().unwrap_or_default();
            tracing::warn!("no llama-server found ({reason}); local models are unavailable");
        }
    }
    found
}

/// Whether `folder` is missing or empty.
fn is_empty(folder: &Path) -> bool {
    match fs::read_dir(folder) {
        Ok(mut entries) => entries.next().is_none(),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Logs that an interrupted install was put back (S-13.15).
fn restored(folders: &Folders) {
    tracing::warn!(
        "put the llama.cpp install back from {} after an interrupted install",
        folders.rollback.display()
    );
}

/// Logs that putting an interrupted install back failed (S-13.15).
fn not_restored(folders: &Folders, reason: &str) {
    tracing::error!(
        "cannot put the llama.cpp install back from {} after an interrupted install ({reason})",
        folders.rollback.display()
    );
}

#[cfg(test)]
#[path = "llama-tests.rs"]
mod tests;
