//! llama.cpp's release list and "the latest release" (S-13.4, S-13.8).
//!
//! The latest release is the newest release tagged `b<number>`, by
//! publication date, that is not a draft and has at least one build file;
//! GitHub's prerelease mark is not used. The list is read in pages of
//! [`PER_PAGE`], stopping at the first page with a usable release, at most
//! [`MAX_PAGES`] pages (OVERNIGHT-DECISIONS.md 168), each with the same
//! time limits as any GitHub request.

use reqwest::header::LINK;

use super::{GitHub, REPO, Release, chain, has_build_files};

/// Releases asked for per page.
pub(crate) const PER_PAGE: u32 = 100;

/// Pages read at most.
pub(crate) const MAX_PAGES: u32 = 10;

/// S-13.4's error when no release qualifies.
pub(crate) const NO_PUBLISHED_RELEASE: &str = "llama.cpp has no published release";

impl GitHub {
    /// The request for page `page` of the release list.
    pub(crate) fn list_request(&self, page: u32) -> Result<reqwest::Request, String> {
        self.list_request_of(PER_PAGE, page)
    }

    /// The request for page `page` of the release list, `per_page`
    /// releases a page.
    pub(crate) fn list_request_of(
        &self,
        per_page: u32,
        page: u32,
    ) -> Result<reqwest::Request, String> {
        self.request(&format!(
            "{}/repos/{REPO}/releases?per_page={per_page}&page={page}",
            self.api
        ))
    }

    /// The release asked for by `tag`, or the latest release (S-13.4).
    pub(crate) async fn chosen_release(&self, tag: Option<&str>) -> Result<Release, String> {
        match tag {
            Some(tag) => self.release(tag).await,
            None => self.latest().await,
        }
    }

    /// The latest release (S-13.4).
    pub(crate) async fn latest(&self) -> Result<Release, String> {
        for page in 1..=MAX_PAGES {
            let (releases, more) = self.list_page(page).await?;
            if let Some(newest) = newest(releases) {
                return Ok(newest);
            }
            if !more {
                break;
            }
        }
        Err(NO_PUBLISHED_RELEASE.to_owned())
    }

    /// Page `page` of the release list, and whether GitHub says another
    /// page follows (its `Link` header's `rel="next"`).
    async fn list_page(&self, page: u32) -> Result<(Vec<Release>, bool), String> {
        let request = self.list_request(page)?;
        let response = self
            .client
            .execute(request)
            .await
            .map_err(|error| format!("cannot reach GitHub ({})", chain(&error)))?;
        let status = response.status();
        if !status.is_success() {
            return Err(self.refusal(response).await);
        }
        let more = response
            .headers()
            .get_all(LINK)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .any(|value| value.contains("rel=\"next\""));
        let unreadable =
            |reason: String| format!("GitHub's release list cannot be read ({reason})");
        let body = response
            .bytes()
            .await
            .map_err(|error| unreadable(chain(&error)))?;
        let releases: Vec<Release> =
            serde_json::from_slice(&body).map_err(|error| unreadable(error.to_string()))?;
        Ok((releases, more))
    }
}

/// Whether `tag` may be asked for: only ASCII letters, digits, `.`, `_`
/// and `-` (S-13.4).
pub(crate) fn tag_allowed(tag: &str) -> bool {
    !tag.is_empty()
        && tag
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

/// Whether `tag` is `b<number>`.
pub(crate) fn is_build_tag(tag: &str) -> bool {
    tag.strip_prefix('b')
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `release` can be installed: tagged `b<number>`, not a draft,
/// with at least one build file (S-13.4).
pub(crate) fn usable(release: &Release) -> bool {
    !release.draft && is_build_tag(&release.tag_name) && has_build_files(release)
}

/// The newest usable release of `releases` by publication date; of two
/// published at the same moment, the one listed first. A date not in
/// GitHub's form counts as older than any.
pub(crate) fn newest(releases: Vec<Release>) -> Option<Release> {
    let mut best: Option<(Option<String>, Release)> = None;
    for release in releases.into_iter().filter(usable) {
        let at = release.published_at.clone().filter(|at| utc_seconds(at));
        if best.as_ref().is_none_or(|(newest, _)| at > *newest) {
            best = Some((at, release));
        }
    }
    best.map(|(_, release)| release)
}

/// Whether `at` is GitHub's `YYYY-MM-DDTHH:MM:SSZ`, which sorts as text in
/// time order.
fn utc_seconds(at: &str) -> bool {
    let bytes = at.as_bytes();
    bytes.len() == 20
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            10 => *byte == b'T',
            13 | 16 => *byte == b':',
            19 => *byte == b'Z',
            _ => byte.is_ascii_digit(),
        })
}

#[cfg(test)]
#[path = "releases-tests.rs"]
mod tests;
