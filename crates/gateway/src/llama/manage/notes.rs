//! Release notes (S-13.28 to S-13.30): the changes each llama.cpp build
//! release names on the first line of its notes. GitHub's text is
//! untrusted data: it is only ever returned as JSON text, and only links
//! to `https://github.com/` are kept as links (S-13.30).
//!
//! The listing (S-13.29) and the link rule (S-13.30) are here and in
//! [`summary`]; the query ([`query`]), reading the releases from GitHub
//! ([`read`]), keeping each read ([`kept`]) and the answer of
//! `GET /admin/llama/release-notes` ([`answer`], S-13.28) in their own
//! files.

pub(crate) mod answer;
pub(crate) mod kept;
pub(crate) mod query;
pub(crate) mod read;
pub(crate) mod summary;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(crate) use summary::Link;

use crate::llama::github::REPO;
use crate::llama::github::releases::{is_build_tag, tag_allowed};

/// At most this many changes are listed (S-13.29).
pub(crate) const MAX_CHANGES: usize = 50;

/// One release as the release notes read it.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct NoteRelease {
    /// Its tag, such as `b12503`.
    pub(crate) tag_name: String,
    /// Whether it is a draft (not listed).
    #[serde(default)]
    pub(crate) draft: bool,
    /// Its notes, as GitHub's Markdown.
    #[serde(default)]
    pub(crate) body: Option<String>,
}

/// One change (S-13.29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "LlamaReleaseChange")]
pub(crate) struct Change {
    /// The first line of the release's notes, as plain text, at most 500
    /// characters: a longer one is cut and ends with `…`.
    pub(crate) summary: String,
    /// The release's own page, then the GitHub links in that line.
    pub(crate) links: Vec<Link>,
}

/// The changes listed, with how many there are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Listing {
    /// At most [`MAX_CHANGES`], newest first.
    pub(crate) changes: Vec<Change>,
    /// How many changes there are in all.
    pub(crate) total_changes: usize,
    /// Whether there are more than [`MAX_CHANGES`].
    pub(crate) truncated: bool,
    /// Whether the installed release was reached: otherwise these are the
    /// changes read before the read stopped.
    pub(crate) complete: bool,
}

/// The changes of `releases` (newest first) published after `installed`:
/// those before it in the list, counting only build releases (`b` and a
/// number; decision 197) and leaving drafts out (S-13.29).
pub(crate) fn changes(releases: &[NoteRelease], installed: &str) -> Listing {
    let mut listing = Listing::default();
    for release in releases
        .iter()
        .take_while(|release| release.tag_name != installed)
        .filter(|release| !release.draft && is_build_tag(&release.tag_name))
    {
        listing.total_changes += 1;
        if listing.changes.len() < MAX_CHANGES {
            listing.changes.push(change(release));
        }
    }
    listing.truncated = listing.total_changes > MAX_CHANGES;
    listing
}

/// `release`'s change: its first line, its page and that line's links.
fn change(release: &NoteRelease) -> Change {
    let line = release
        .body
        .as_deref()
        .and_then(summary::first_line)
        .unwrap_or_default();
    let mut links = Vec::new();
    if tag_allowed(&release.tag_name) {
        links.push(Link {
            label: release.tag_name.clone(),
            url: format!(
                "https://github.com/{REPO}/releases/tag/{}",
                release.tag_name
            ),
        });
    }
    links.extend(summary::links(line));
    Change {
        summary: summary::summary(line),
        links,
    }
}

#[cfg(test)]
#[path = "notes-tests.rs"]
mod tests;
