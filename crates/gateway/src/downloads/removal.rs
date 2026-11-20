//! Downloads and Remove from disk (S-19.24) kept apart: a repo is not
//! removed while a download writes it, or while one of its models loads
//! (a load may be fetching files, the shared projector among them); and
//! while it is removed, no download of it starts (OVERNIGHT-DECISIONS.md).

use axum::http::StatusCode;

use super::{Downloads, Jobs};
use crate::download::pick::parse_source;
use crate::http::error::{ApiError, ErrorType};

/// A repo held against new downloads while it is removed from disk; given
/// back when dropped.
#[derive(Debug)]
pub(crate) struct Removing {
    jobs: Jobs,
    key: String,
}

impl Drop for Removing {
    fn drop(&mut self) {
        let mut table = self.jobs.table();
        if let Some(at) = table.removing.iter().position(|key| *key == self.key) {
            table.removing.remove(at);
        }
    }
}

/// 409 for a download of `repo` asked for while it is removed from disk.
pub(super) fn being_removed(repo: &str) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorType::InvalidRequest,
        "remove_in_progress",
        format!("'{repo}' is being removed from disk; start the download again when that is done"),
    )
}

/// 409 for removing `name` of `repo` while a download or load of the repo
/// runs.
fn download_in_progress(name: &str, repo: &str) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorType::InvalidRequest,
        "download_in_progress",
        format!(
            "'{name}' was not removed: a download or load of '{repo}' is in progress; wait for it to finish (or cancel it), then try again"
        ),
    )
}

impl Downloads {
    /// Whether a model of `repo` other than `except` is downloading or
    /// loading.
    fn repo_loading_except(&self, repo: &str, except: &str) -> bool {
        self.models.loading_names().iter().any(|name| {
            name != except
                && parse_source(self.source_of(name))
                    .is_ok_and(|source| source.repo_name().eq_ignore_ascii_case(repo))
        })
    }

    /// Checks, before the model `name` of `repo` is unloaded, that nothing
    /// else writes `repo`; `shown` is `name` as the caller sees it.
    pub(crate) fn check_removal(
        &self,
        repo: &str,
        name: &str,
        shown: &str,
    ) -> Result<(), ApiError> {
        let table = self.jobs.table();
        if table.writes_repo(repo) || self.repo_loading_except(repo, name) {
            return Err(download_in_progress(shown, repo));
        }
        Ok(())
    }

    /// Holds `repo` against new downloads while the model `name` is removed
    /// (no load begins meanwhile: the caller holds the loads back), unless
    /// a download or another load of it runs.
    pub(crate) fn hold_removal(
        &self,
        repo: &str,
        name: &str,
        shown: &str,
    ) -> Result<Removing, ApiError> {
        let mut table = self.jobs.table();
        if table.writes_repo(repo) || self.repo_loading_except(repo, name) {
            return Err(download_in_progress(shown, repo));
        }
        let key = repo.to_ascii_lowercase();
        table.removing.push(key.clone());
        Ok(Removing {
            jobs: self.jobs.clone(),
            key,
        })
    }
}
