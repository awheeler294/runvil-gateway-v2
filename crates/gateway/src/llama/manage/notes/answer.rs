//! `GET /admin/llama/release-notes`'s answer (S-13.28).
//!
//! Only the Gateway's own install (`own`, S-13.22) with an install record
//! is looked at; otherwise the answer is the defaults. The installed
//! release is the record's; the newest is S-13.23's latest release (kept
//! for a day, not refreshed by `force_refresh`), or the query's
//! `latest_tag` when the query gives both tags and its `installed_tag` is
//! the installed one. When the newest cannot be read, only `installed_tag`
//! is given; when the installed release is not behind it (S-13.24's rule),
//! the answer stops after the two tags. Otherwise `release_url` is the
//! newest release's page and the changes are read ([`super::read`], kept by
//! [`super::kept`]). The whole request, the latest release's lookup and the
//! wait for another read included, ends by one deadline: the overall limit
//! (decision 186's 30 seconds).
//!
//! When the read stops before reaching the installed release (its pages
//! ran out, a page failed or the deadline came), the answer is not
//! `matched` and `error` is `release_notes_unavailable`, but it still lists
//! the newest of the changes read, `total_changes` counting those read and
//! `truncated` true, since more are left unread (proposed decision, 9f
//! review).

use schemars::JsonSchema;
use serde::Serialize;

use super::query::Asked;
use super::{Change, Listing, changes, read};
use crate::llama::find::Source;
use crate::llama::github::releases::tag_allowed;
use crate::llama::github::{GitHub, REPO};
use crate::llama::manage::Manage;
use crate::llama::manage::update_check::update_available;
use crate::llama::record;

/// `error` when the releases between cannot be read (S-13.29).
pub(crate) const UNAVAILABLE: &str = "release_notes_unavailable";

/// `GET /admin/llama/release-notes`'s answer (S-13.28).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "LlamaReleaseNotes")]
pub(crate) struct Notes {
    /// Whether the releases between the installed and the newest could be
    /// read.
    pub(crate) matched: bool,
    /// The installed release.
    pub(crate) installed_tag: Option<String>,
    /// The newest release.
    pub(crate) latest_tag: Option<String>,
    /// At most 50 changes, newest first.
    pub(crate) changes: Vec<Change>,
    /// How many changes there are in all.
    pub(crate) total_changes: usize,
    /// Whether there are more than 50.
    pub(crate) truncated: bool,
    /// The newest release's page, under `https://github.com/`.
    pub(crate) release_url: Option<String>,
    /// `release_notes_unavailable` when the releases between cannot be
    /// read.
    pub(crate) error: Option<&'static str>,
}

/// The page of the release tagged `tag`, under `https://github.com/`.
pub(crate) fn release_page(tag: &str) -> String {
    format!("https://github.com/{REPO}/releases/tag/{tag}")
}

impl Manage {
    /// The release notes `asked` for (S-13.28).
    pub(crate) async fn release_notes(&self, asked: &Asked) -> Notes {
        let deadline = tokio::time::Instant::now() + self.update_limit;
        let mut notes = Notes::default();
        if self.source() != Some(Source::Own) {
            return notes;
        }
        let Some(record) = record::read(&self.folders.install) else {
            return notes;
        };
        let installed = record.tag;
        notes.installed_tag = Some(installed.clone());
        let latest = match (&asked.installed_tag, &asked.latest_tag) {
            (Some(given), Some(latest)) if *given == installed => latest.clone(),
            _ => match self.kept_latest(deadline).await {
                Ok(tag) => tag,
                Err(_) => return notes,
            },
        };
        notes.latest_tag = Some(latest.clone());
        if !update_available(&installed, &latest) {
            return notes;
        }
        notes.release_url = tag_allowed(&latest).then(|| release_page(&latest));
        let read = || self.read_between(&installed, &latest, deadline);
        let kept = self
            .notes
            .get(&installed, &latest, asked.force, &self.hold, deadline, read)
            .await;
        match kept {
            Some(listing) => {
                notes.matched = listing.complete;
                notes.changes = listing.changes;
                notes.total_changes = listing.total_changes;
                notes.truncated = listing.truncated || !listing.complete;
                if !listing.complete {
                    notes.error = Some(UNAVAILABLE);
                }
            }
            None => notes.error = Some(UNAVAILABLE),
        }
        notes
    }

    /// The changes between `installed` and `latest` read from GitHub by
    /// `deadline`: complete when the installed release was reached, else
    /// those read, if any.
    async fn read_between(
        &self,
        installed: &str,
        latest: &str,
        deadline: tokio::time::Instant,
    ) -> Result<Listing, String> {
        let github = GitHub::new(
            self.environment.github_api.as_deref(),
            self.environment.token.as_deref(),
        )?
        .with_hold(self.hold.clone());
        let mut found = Vec::new();
        let walk = read::between(&github, installed, latest, read::READ_LIMIT, &mut found);
        let walked = tokio::time::timeout_at(deadline, walk)
            .await
            .unwrap_or_else(|_| Err(self.too_late()));
        let mut listing = changes(&found, installed);
        match walked {
            Ok(()) => listing.complete = true,
            Err(reason) if found.is_empty() => return Err(reason),
            Err(reason) => {
                tracing::warn!("the llama.cpp release notes were read only in part: {reason}");
            }
        }
        Ok(listing)
    }

    /// S-13.23's latest release's tag (kept, not refreshed), by `deadline`
    /// (decision 186); past it, kept as a failure.
    async fn kept_latest(&self, deadline: tokio::time::Instant) -> Result<String, String> {
        let looked = tokio::time::timeout_at(
            deadline,
            self.latest.get(false, &self.hold, || self.ask_latest()),
        )
        .await;
        looked
            .unwrap_or_else(|_| self.latest.keep(Err(self.too_late())))
            .map(|release| release.tag_name)
    }
}

#[cfg(test)]
#[path = "answer-tests.rs"]
mod tests;
