//! The automatic first install (S-13.41): the latest release (S-13.4)
//! with the automatic backend choice for this computer (S-13.5, S-13.6),
//! recorded as `auto` (S-13.19). It asks nobody, so the large-download
//! confirmation does not apply (S-13.10).

use std::path::PathBuf;

use super::Environment;
use super::choose::AUTO;
use super::install::{self, Request};
use super::place::Folders;
use crate::progress::Progress;

/// Installs llama.cpp into `folders` as S-13.41 says; the installed
/// program, or why the install failed.
pub(super) fn automatic_install(
    folders: &Folders,
    environment: &Environment,
    progress: &Progress,
) -> Result<PathBuf, String> {
    let request = Request {
        tag: None,
        backend: Some(AUTO),
        large_allowed: true,
        confirm_with: "",
    };
    install::blocking(folders, environment, progress, request)
}
