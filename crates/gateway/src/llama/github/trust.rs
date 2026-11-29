//! Which GitHub addresses the llama.cpp side trusts (the owner's decision
//! 620, milestone 19.2; S-13.3, S-13.8), as the `cloudflared` download does
//! (`tunnel/download.rs`, whose pattern this copies: sharing it would move
//! code between areas).
//!
//! `RUNVIL_GITHUB_API_URL` is used only when it is an address on this
//! computer (a stand-in for tests). Release files come only over https from
//! GitHub's own hosts, and redirects are followed only there (or, with a
//! stand-in API, on this computer), at most [`REDIRECTS`].

use std::sync::Once;

use reqwest::Url;
use reqwest::redirect::Policy;

use super::DEFAULT_API;

/// The most redirects followed for one request.
pub(crate) const REDIRECTS: usize = 5;

/// The hosts GitHub serves release files from.
const FILE_HOSTS: [&str; 3] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// GitHub's API host, which a redirect may also go to (an API answer
/// moved within the API).
const API_HOST: &str = "api.github.com";

/// The warning about an unused `RUNVIL_GITHUB_API_URL` is given once.
static WARNED: Once = Once::new();

/// Whether `url` is on this computer.
fn on_this_computer(url: &Url) -> bool {
    matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}

/// The GitHub API address to use, given `RUNVIL_GITHUB_API_URL` as
/// `given` (blank counts as not given). An address on this computer is
/// used as it is (a stand-in). Any other address given is refused in test
/// builds (`test_build`, so a test never reaches off this computer, R-42)
/// and, in other builds, not used: GitHub itself is, with one warning.
pub(crate) fn chosen_api(given: Option<&str>, test_build: bool) -> Result<String, String> {
    let given = given
        .map(str::trim)
        .filter(|given| !given.is_empty())
        .map(|given| given.trim_end_matches('/'));
    let Some(given) = given else {
        return Ok(DEFAULT_API.to_owned());
    };
    if Url::parse(given).is_ok_and(|url| on_this_computer(&url)) {
        return Ok(given.to_owned());
    }
    if test_build {
        return Err(format!(
            "RUNVIL_GITHUB_API_URL ({given}) is not used: test builds ask only a GitHub on this computer"
        ));
    }
    WARNED.call_once(|| {
        tracing::warn!(
            "RUNVIL_GITHUB_API_URL ({given}) is not used for llama.cpp: only an address on this computer is; asking GitHub itself"
        );
    });
    Ok(DEFAULT_API.to_owned())
}

/// Whether a release file may be fetched from `url`: https on GitHub's
/// own file hosts at the default port with no user name or password, or,
/// when the API is a stand-in on this computer (`local_api`), an address
/// on this computer.
pub(crate) fn trusted_file_address(url: &str, local_api: bool) -> bool {
    Url::parse(url).is_ok_and(|url| trusted(&url, local_api, &FILE_HOSTS))
}

/// Whether a redirect may be followed to `url`: as
/// [`trusted_file_address`], GitHub's API host included.
pub(crate) fn trusted_redirect(url: &Url, local_api: bool) -> bool {
    trusted(url, local_api, &FILE_HOSTS) || trusted(url, local_api, &[API_HOST])
}

/// `url` is https on one of `hosts` at the default port with no user name
/// or password, or on this computer when `local_api`.
fn trusted(url: &Url, local_api: bool, hosts: &[&str]) -> bool {
    let github = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| hosts.contains(&host));
    github || (local_api && on_this_computer(url))
}

/// The redirect rule for every GitHub request: at most [`REDIRECTS`],
/// each only to a trusted address ([`trusted_redirect`]).
pub(crate) fn redirects(local_api: bool) -> Policy {
    Policy::custom(move |attempt| {
        // `previous` holds every address asked so far, the first included.
        if attempt.previous().len() > REDIRECTS {
            attempt.error("too many redirects")
        } else if trusted_redirect(attempt.url(), local_api) {
            attempt.follow()
        } else {
            let to = attempt.url().to_string();
            attempt.error(format!(
                "a redirect to {to}, which is not one of GitHub's addresses"
            ))
        }
    })
}

#[cfg(test)]
#[path = "trust-tests.rs"]
mod tests;
