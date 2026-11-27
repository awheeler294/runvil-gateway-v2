//! The swap installer program (PLAN-SWAP-INSTALLER.md). 16.30 runs it from
//! a command line and prints each message; 16.31 adds the message boxes.
//!
//! Release builds find the local app-data folder from Windows itself and
//! read the one registry value Workshop's installer writes. Test builds
//! (debug assertions on) never read the registry: they take its stand-in
//! from [`TEST_REGISTRY`], and the local app-data folder from
//! `LOCALAPPDATA`, which the test safeguard then judges.

use std::path::PathBuf;
use std::process::ExitCode;

use swap_installer::{Environment, Outcome, cli};

// The registry is read only in release builds; naming the library here
// keeps Cargo from calling it unused in test builds.
#[cfg(all(windows, debug_assertions))]
use windows_registry as _;

/// Test builds only: the folder the registry stand-in says Runvil is in.
#[cfg(debug_assertions)]
const TEST_REGISTRY: &str = "RUNVIL_SWAP_TEST_REGISTRY";

/// Program entry point.
fn main() -> ExitCode {
    let args = match cli::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            println!("{problem}\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };
    let environment = Environment {
        given: args.folder,
        registry: registry_folder(),
        local_app_data: local_app_data(),
        program_files: program_files(),
    };
    let installer = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            println!("This file cannot find itself ({error}). Nothing was changed.");
            return ExitCode::FAILURE;
        }
    };
    let yes = args.yes;
    let outcome = swap_installer::run(&installer, &environment, &mut |_question| yes);
    println!("{}", outcome.message());
    if matches!(outcome, Outcome::NotConfirmed { .. }) {
        println!("To go ahead, run it again with --yes.");
    }
    if outcome.succeeded() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// A variable's value as a folder; an empty one counts as none.
fn folder_from(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Folders only an administrator can change, as Windows names them.
fn program_files() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .into_iter()
        .filter_map(folder_from)
        .collect()
}

#[cfg(debug_assertions)]
fn local_app_data() -> Option<PathBuf> {
    folder_from("LOCALAPPDATA")
}

#[cfg(not(debug_assertions))]
fn local_app_data() -> Option<PathBuf> {
    dirs::data_local_dir()
}

#[cfg(debug_assertions)]
fn registry_folder() -> Option<PathBuf> {
    folder_from(TEST_REGISTRY)
}

/// The unnamed value of `HKCU\Software\Runvil\Runvil`, where Workshop's
/// installer records its folder; read only, never written.
#[cfg(all(windows, not(debug_assertions)))]
fn registry_folder() -> Option<PathBuf> {
    let key = windows_registry::CURRENT_USER
        .options()
        .read()
        .open(r"Software\Runvil\Runvil")
        .ok()?;
    key.get_string("")
        .ok()
        .filter(|text| !text.is_empty())
        .map(PathBuf::from)
}

#[cfg(all(not(windows), not(debug_assertions)))]
fn registry_folder() -> Option<PathBuf> {
    None
}
