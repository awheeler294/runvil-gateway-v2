//! Reading the releases between the installed release and the newest one
//! from GitHub (S-13.28, S-13.29): GitHub's release list, newest first,
//! from the newest release down to (not including) the installed one
//! (OVERNIGHT-DECISIONS.md 199), in pages of [`PER_PAGE`], at most
//! [`MAX_PAGES`]. llama.cpp's releases are large (about 73 KB each, with
//! their many build files), so a page of 100 is over 4 MiB; a page of 25 is
//! about 1.8 MB (9f review). When the installed release is not reached, what
//! was read is kept for the answer.
//!
//! Each read (one page) has a 6-second limit; an answer over 4 MiB, not
//! JSON of the expected shape (a list of release objects), or not 2xx
//! counts as no release, so the releases between cannot be read. A list
//! entry that is not a release object is left out. A rate-limit answer
//! starts the hold (S-13.9) through [`GitHub::refusal`].

use std::time::Duration;

use reqwest::header::LINK;

use super::NoteRelease;
use crate::llama::github::{GitHub, chain};

/// Releases asked for per page: small enough to stay well under
/// [`MAX_ANSWER`].
pub(crate) const PER_PAGE: u32 = 25;

/// Pages read at most (250 releases, about a month of llama.cpp's).
pub(crate) const MAX_PAGES: u32 = 10;

/// How long each read may take.
pub(crate) const READ_LIMIT: Duration = Duration::from_secs(6);

/// The largest answer read.
pub(crate) const MAX_ANSWER: usize = 4 * 1024 * 1024;

/// The releases listed from `latest` (included) down to `installed` (not
/// included), newest first, put in `found` as they are read, each page
/// within `limit`. `Ok` when the installed release was reached; otherwise
/// `found` holds what was read from `latest` down (empty if `latest` was
/// not reached either).
pub(crate) async fn between(
    github: &GitHub,
    installed: &str,
    latest: &str,
    limit: Duration,
    found: &mut Vec<NoteRelease>,
) -> Result<(), String> {
    let mut listing = false;
    for page in 1..=MAX_PAGES {
        let (releases, more) = tokio::time::timeout(limit, list_page(github, page))
            .await
            .unwrap_or_else(|_| {
                Err(format!(
                    "GitHub did not answer within {} ms",
                    limit.as_millis()
                ))
            })?;
        for release in releases {
            if release.tag_name == installed {
                return if listing {
                    Ok(())
                } else {
                    Err(format!(
                        "release {latest} is not listed before the installed release {installed}"
                    ))
                };
            }
            listing = listing || release.tag_name == latest;
            if listing {
                found.push(release);
            }
        }
        if !more {
            break;
        }
    }
    Err(format!(
        "the installed release {installed} is not in GitHub's release list"
    ))
}

/// Page `page` of the release list, and whether another page follows
/// (GitHub's `Link` header's `rel="next"`).
async fn list_page(github: &GitHub, page: u32) -> Result<(Vec<NoteRelease>, bool), String> {
    let request = github.list_request_of(PER_PAGE, page)?;
    let response = github
        .client()
        .execute(request)
        .await
        .map_err(|error| format!("cannot reach GitHub ({})", chain(&error)))?;
    if !response.status().is_success() {
        return Err(github.refusal(response).await);
    }
    let more = response
        .headers()
        .get_all(LINK)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| value.contains("rel=\"next\""));
    let body = capped(response).await?;
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&body)
        .map_err(|error| format!("GitHub's release list cannot be read ({error})"))?;
    let releases = entries
        .into_iter()
        .filter(serde_json::Value::is_object)
        .filter_map(|entry| serde_json::from_value(entry).ok())
        .collect();
    Ok((releases, more))
}

/// The body of `response`, refused when over [`MAX_ANSWER`] bytes.
async fn capped(mut response: reqwest::Response) -> Result<Vec<u8>, String> {
    let too_big = || format!("GitHub's release list is over {MAX_ANSWER} bytes");
    if response
        .content_length()
        .is_some_and(|length| usize::try_from(length).map_or(true, |length| length > MAX_ANSWER))
    {
        return Err(too_big());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("GitHub's release list cannot be read ({})", chain(&error)))?
    {
        if body.len() + chunk.len() > MAX_ANSWER {
            return Err(too_big());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
#[path = "read-tests.rs"]
mod tests;
