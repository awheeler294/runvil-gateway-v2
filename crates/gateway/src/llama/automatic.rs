//! The automatic first install (S-13.41): the latest release (S-13.4)
//! with the automatic backend choice for this computer (S-13.5, S-13.6),
//! recorded as `auto` (S-13.19).

use std::path::PathBuf;

use super::choose::{self, AUTO, Platform};
use super::github::GitHub;
use super::place::{self, Folders};
use super::{Environment, install};
use crate::progress::Progress;
use crate::system::hardware;

/// Installs llama.cpp into `folders` as S-13.41 says; the installed
/// program, or why the install failed.
pub(super) fn automatic_install(
    folders: &Folders,
    environment: &Environment,
    progress: &Progress,
) -> Result<PathBuf, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("cannot start the download's async runtime ({error})"))?;
    let github = GitHub::new(
        environment.github_api.as_deref(),
        environment.token.as_deref(),
    )?;
    tracing::info!("looking at this computer's graphics hardware...");
    let hardware = hardware::once(&environment.tools);
    tracing::debug!("graphics hardware: {hardware:?}");
    let platform = Platform::this();
    // Nothing asked for and nothing remembered: the automatic choice.
    let choice = choose::choose(None, None, &hardware, platform)?;
    let plan = install::Plan {
        github: &github,
        folders,
        tag: None,
        choice,
        hardware: &hardware,
        platform,
        backend_choice: AUTO,
        progress,
        version_limit: place::VERSION_LIMIT,
    };
    runtime.block_on(install::install(&plan))
}
