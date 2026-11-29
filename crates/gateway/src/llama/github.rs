//! Asking GitHub for llama.cpp's official releases (S-13.3, S-13.4,
//! S-13.8): one release by its tag here, the release list and the latest
//! release in [`releases`].
//!
//! The API address is `https://api.github.com`, or `RUNVIL_GITHUB_API_URL`
//! when that is an address on this computer (a stand-in for tests; any
//! other is refused in test builds and not used in others, [`trust`]).
//! Release files come only over https from GitHub's own hosts, and
//! redirects are followed only there, at most 5. A token in `GH_TOKEN` or
//! `GITHUB_TOKEN` goes as a bearer token only to `api.github.com` itself,
//! over https on port 443, and never with a file download.

pub(crate) mod proxy;
pub(crate) mod releases;
pub(crate) mod trust;

use std::time::{Duration, SystemTime};

use reqwest::header::{ACCEPT, AUTHORIZATION, USER_AGENT};
use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;

use super::manage::hold::{BODY_START, Hold, rate_limit};

/// GitHub's API address.
pub(crate) const DEFAULT_API: &str = "https://api.github.com";

/// llama.cpp's official repository (S-13.3).
pub(crate) const REPO: &str = "ggml-org/llama.cpp";

/// What the requests ask for (S-13.8).
const MEDIA_TYPE: &str = "application/vnd.github+json";

/// How long making a connection may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long GitHub may stay silent in the middle of an answer.
const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// One release, as far as the install reads it.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Release {
    /// Its tag, such as `b12503`.
    pub(crate) tag_name: String,
    /// Whether it is a draft (a draft counts as missing, S-13.4).
    #[serde(default)]
    pub(crate) draft: bool,
    /// When it was published, such as `2026-11-01T12:00:00Z` (null for
    /// a draft).
    #[serde(default)]
    pub(crate) published_at: Option<String>,
    /// Its files.
    #[serde(default)]
    pub(crate) assets: Vec<Asset>,
}

/// One release file.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Asset {
    /// Its name.
    pub(crate) name: String,
    /// Its size in bytes.
    #[serde(default)]
    pub(crate) size: u64,
    /// GitHub's checksum, `sha256:<64 hex digits>`, if published.
    #[serde(default)]
    pub(crate) digest: Option<String>,
    /// Where it is downloaded from.
    pub(crate) browser_download_url: String,
}

impl Asset {
    /// The published SHA-256 in lower case, when the digest is
    /// `sha256:<64 hex digits>` (S-13.11).
    pub(crate) fn sha256(&self) -> Option<String> {
        let hex = self.digest.as_deref()?.strip_prefix("sha256:")?;
        (hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| hex.to_ascii_lowercase())
    }
}

/// The GitHub API, and the one HTTP client the install uses.
#[derive(Debug, Clone)]
pub(crate) struct GitHub {
    api: String,
    /// Whether the API is a stand-in on this computer ([`trust`]).
    local_api: bool,
    token: Option<String>,
    client: Client,
    /// The rate-limit hold a refusal starts, for the lookups that keep
    /// one (S-13.9).
    hold: Option<Hold>,
}

impl GitHub {
    /// GitHub at `api` (`None`: [`DEFAULT_API`]), with `token` sent only
    /// where S-13.8 allows.
    pub(crate) fn new(api: Option<&str>, token: Option<&str>) -> Result<Self, String> {
        let api = trust::chosen_api(api, cfg!(debug_assertions))?;
        let local_api = api != DEFAULT_API;
        let token = token
            .map(str::trim)
            .filter(|token| !token.is_empty() && token_allowed(&api))
            .map(str::to_owned);
        let client = outside_client()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .redirect(trust::redirects(local_api))
            .build()
            .map_err(|error| format!("cannot set up the HTTP client ({error})"))?;
        Ok(Self {
            api,
            local_api,
            token,
            client,
            hold: None,
        })
    }

    /// The same, starting  when GitHub rate limits it (S-13.9).
    pub(crate) fn with_hold(mut self, hold: Hold) -> Self {
        self.hold = Some(hold);
        self
    }

    /// S-13.8's error for the refused `response`, starting the hold when
    /// it is a rate limit (S-13.9).
    pub(crate) async fn refusal(&self, mut response: reqwest::Response) -> String {
        let status = response.status();
        if let Some(hold) = &self.hold
            && matches!(status.as_u16(), 403 | 429)
        {
            let headers = response.headers().clone();
            let mut start = Vec::new();
            while start.len() < BODY_START {
                match response.chunk().await {
                    Ok(Some(chunk)) => start.extend_from_slice(&chunk),
                    _ => break,
                }
            }
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            if let Some(length) = rate_limit(status.as_u16(), &headers, &start, now) {
                hold.start(length);
            }
        }
        refused(status)
    }

    /// The HTTP client, for the file downloads (which never carry the
    /// token).
    pub(crate) fn client(&self) -> &Client {
        &self.client
    }

    /// Whether a release file may be downloaded from `url`
    /// ([`trust::trusted_file_address`]).
    pub(crate) fn trusts_file(&self, url: &str) -> bool {
        trust::trusted_file_address(url, self.local_api)
    }

    /// The request for the release tagged `tag`.
    pub(crate) fn release_request(&self, tag: &str) -> Result<reqwest::Request, String> {
        self.request(&format!("{}/repos/{REPO}/releases/tags/{tag}", self.api))
    }

    /// A request for `url` on the API: GitHub's JSON, with the token when
    /// one may go there (S-13.8).
    fn request(&self, url: &str) -> Result<reqwest::Request, String> {
        let mut request = self
            .client
            .get(url)
            .header(ACCEPT, MEDIA_TYPE)
            .header(USER_AGENT, user_agent());
        if let Some(token) = &self.token {
            request = request.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        request
            .build()
            .map_err(|error| format!("cannot ask GitHub at {url} ({})", chain(&error)))
    }

    /// The release tagged `tag` (S-13.4): a tag with characters other
    /// than ASCII letters, digits, `.`, `_` and `-` is refused without
    /// asking; a draft, a release not tagged `b<number>`, or one without
    /// build files counts as missing.
    pub(crate) async fn release(&self, tag: &str) -> Result<Release, String> {
        if !releases::tag_allowed(tag) {
            return Err(no_release(tag));
        }
        let request = self.release_request(tag)?;
        let response = self
            .client
            .execute(request)
            .await
            .map_err(|error| format!("cannot reach GitHub ({})", chain(&error)))?;
        let status = response.status();
        if status == StatusCode::NOT_FOUND {
            return Err(no_release(tag));
        }
        if !status.is_success() {
            return Err(self.refusal(response).await);
        }
        let unreadable =
            |reason: String| format!("GitHub's answer for release {tag} cannot be read ({reason})");
        let body = response
            .bytes()
            .await
            .map_err(|error| unreadable(chain(&error)))?;
        let release: Release =
            serde_json::from_slice(&body).map_err(|error| unreadable(error.to_string()))?;
        if !releases::usable(&release) || release.tag_name != tag {
            return Err(no_release(tag));
        }
        Ok(release)
    }
}

/// The `User-Agent` every request carries (GitHub refuses requests
/// without one).
pub(crate) fn user_agent() -> String {
    format!("runvil-gateway/{}", env!("CARGO_PKG_VERSION"))
}

/// The start of every client for places off this computer (GitHub, Hugging
/// Face). A release build follows the computer's proxy settings, read as
/// reqwest's `system-proxy` reads them (spec R-7): the `HTTPS_PROXY`,
/// `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY` variables, else Windows'
/// Internet settings; this computer's own addresses always go direct
/// ([`proxy`], OVERNIGHT-DECISIONS.md 163). Test builds (any build with
/// debug assertions, R-41) use no proxy, so a test never reads the
/// computer's proxy settings (spec R-42; OVERNIGHT-DECISIONS.md 143).
pub(crate) fn outside_client() -> reqwest::ClientBuilder {
    let builder = Client::builder();
    if cfg!(debug_assertions) {
        builder.no_proxy()
    } else {
        proxy::through(builder, proxy::computer())
    }
}

/// Whether a token may go to `api`: only `api.github.com` over https on
/// port 443 (S-13.8).
pub(crate) fn token_allowed(api: &str) -> bool {
    Url::parse(api).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str() == Some("api.github.com")
            && url.port_or_known_default() == Some(443)
            && url.username().is_empty()
            && url.password().is_none()
    })
}

/// S-13.4's error for a missing release.
pub(crate) fn no_release(tag: &str) -> String {
    format!("no published llama.cpp release is tagged {tag}")
}

/// S-13.8's error for a refused request.
pub(crate) fn refused(status: StatusCode) -> String {
    let code = status.as_u16();
    if matches!(code, 403 | 429) {
        format!(
            "GitHub refused the request ({code}); it may be rate limiting. Set GH_TOKEN to a GitHub token and try again"
        )
    } else {
        format!("GitHub answered {status}")
    }
}

/// `error` and each of its causes, joined by `: `.
pub(crate) fn chain(error: &dyn std::error::Error) -> String {
    crate::startup::causes(error)
}

/// Whether `release` has a build file, `llama-<tag>-bin-<system>.zip` or
/// `.tar.gz` (S-13.4: a release without one counts as missing).
pub(crate) fn has_build_files(release: &Release) -> bool {
    let start = format!("llama-{}-bin-", release.tag_name);
    release.assets.iter().any(|asset| {
        asset.name.len() > start.len()
            && asset.name.starts_with(&start)
            && [".zip", ".tar.gz"]
                .iter()
                .any(|suffix| asset.name.strip_suffix(suffix).is_some())
    })
}

#[cfg(test)]
#[path = "github-tests.rs"]
mod tests;
