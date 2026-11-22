//! The automatic first install (S-13.41): the latest release (S-13.4)
//! with the automatic backend choice for this computer (S-13.5, S-13.6),
//! recorded as `auto` (S-13.19), run as the llama.cpp job with operation
//! `install` (S-13.26). It asks nobody, so the large-download
//! confirmation does not apply (S-13.10).

use std::path::PathBuf;

use super::Environment;
use super::choose::AUTO;
use super::install::{self, Request};
use super::manage::Manage;
use super::manage::job::{Operation, Start};
use super::place::Folders;
use super::record;
use crate::progress::Progress;

/// The job's message when the automatic install fails (S-13.41).
pub(crate) const FAILED: &str = "The automatic llama.cpp install failed.";

/// Installs llama.cpp into `folders` as S-13.41 says, shown in `manage`'s
/// job; the installed program, or why the install failed. A rate limit to
/// its lookups starts the Gateway's hold (S-13.9).
pub(super) fn automatic_install(
    folders: &Folders,
    environment: &Environment,
    progress: &Progress,
    manage: &Manage,
) -> Result<PathBuf, String> {
    let start = Start {
        operation: Operation::Install,
        requested_backend: Some(AUTO),
        from_tag: None,
        automatic: true,
    };
    let job = &manage.job;
    let began = job.begin(start);
    // The job is taken before the look counts as ended, so the install
    // route never races it (OVERNIGHT-DECISIONS.md 191).
    manage.look_ended();
    if !began {
        return Err("llama.cpp is already being installed or updated".to_owned());
    }
    let request = Request {
        tag: None,
        backend: Some(AUTO),
        large_allowed: true,
        confirm_with: "",
        job: Some(job),
        hold: Some(&manage.hold),
    };
    let installed = install::blocking(folders, environment, progress, request);
    match (&installed, record::read(&folders.install)) {
        (Ok(_), Some(record)) => job.succeed(
            &record.tag,
            false,
            format!("Installed llama.cpp {} ({}).", record.tag, record.backend),
        ),
        (Ok(_), None) => job.fail(FAILED, "the new install has no record"),
        (Err(reason), _) => job.fail(FAILED, reason),
    }
    installed
}
