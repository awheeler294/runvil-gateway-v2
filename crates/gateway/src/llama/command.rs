//! The install command, `runvil-gateway --install-llama-cpp` (S-1.6,
//! S-13.16): installs llama.cpp into the program's own llama.cpp folder
//! (S-13.4 to S-13.15, S-13.17), with `--backend` (or the remembered
//! choice, S-13.19), `--llama-tag` and `--confirm-large` (S-13.10), and
//! exits without serving: 0 when installed, 1 with the reason otherwise.
//!
//! Its lines, the install's steps and any failure, go to standard output
//! only, never into `gateway.log`, which a running Gateway owns
//! (OVERNIGHT-DECISIONS.md 169, 181); `main` sets that up before calling
//! [`run`]. It takes no lock: a build in use cannot be moved aside, so the
//! safe swap refuses (S-13.14; decision 172).

use std::process::ExitCode;

use super::Environment;
use super::install::{self, Request};
use super::size;
use crate::progress::Progress;
use crate::startup::cli::Install;
use crate::startup::config_file;
use crate::startup::places::Places;

/// Runs the install command as `options` ask, in `places`.
pub(crate) fn run(places: &Places, options: &Install) -> ExitCode {
    let installed = config_file::places_without_serving(places).and_then(|places| {
        let environment = Environment::from_env(|name| std::env::var_os(name));
        let request = Request {
            tag: options.tag.as_deref(),
            backend: options.backend.as_deref(),
            large_allowed: options.confirm_large,
            confirm_with: size::COMMAND_OPTION,
            job: None,
            hold: None,
        };
        install::blocking(
            &super::folders(&places),
            &environment,
            &Progress::new(),
            request,
        )
    });
    match installed {
        Ok(_) => ExitCode::SUCCESS,
        Err(reason) => {
            tracing::error!("{reason}");
            ExitCode::FAILURE
        }
    }
}
