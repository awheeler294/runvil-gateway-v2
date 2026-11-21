//! Asking GitHub for llama.cpp's official release (S-13.3, S-13.4, S-13.7,
//! S-13.8).
//!
//! The API address is `https://api.github.com`, or `RUNVIL_GITHUB_API_URL`
//! (for tests). A token in `GH_TOKEN` or `GITHUB_TOKEN` goes as a bearer
//! token only to `api.github.com` itself, over https on port 443, and never
//! with a file download. The MVP asks for its one pinned release by tag.

use std::time::Duration;

use reqwest::header::{ACCEPT, AUTHORIZATION, USER_AGENT};
use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;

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
    token: Option<String>,
    client: Client,
}

impl GitHub {
    /// GitHub at `api` (`None`: [`DEFAULT_API`]), with `token` sent only
    /// where S-13.8 allows.
    pub(crate) fn new(api: Option<&str>, token: Option<&str>) -> Result<Self, String> {
        let api = api
            .map(str::trim)
            .filter(|api| !api.is_empty())
            .unwrap_or(DEFAULT_API)
            .trim_end_matches('/')
            .to_owned();
        let token = token
            .map(str::trim)
            .filter(|token| !token.is_empty() && token_allowed(&api))
            .map(str::to_owned);
        let client = outside_client()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(|error| format!("cannot set up the HTTP client ({error})"))?;
        Ok(Self { api, token, client })
    }

    /// The HTTP client, for the file downloads (which never carry the
    /// token).
    pub(crate) fn client(&self) -> &Client {
        &self.client
    }

    /// The request for the release tagged `tag`: GitHub's JSON, with the
    /// token when one may go there (S-13.8).
    pub(crate) fn release_request(&self, tag: &str) -> Result<reqwest::Request, String> {
        let url = format!("{}/repos/{REPO}/releases/tags/{tag}", self.api);
        let mut request = self
            .client
            .get(&url)
            .header(ACCEPT, MEDIA_TYPE)
            .header(USER_AGENT, user_agent());
        if let Some(token) = &self.token {
            request = request.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        request
            .build()
            .map_err(|error| format!("cannot ask GitHub at {url} ({})", chain(&error)))
    }

    /// The release tagged `tag` (S-13.4): a draft, or one without build
    /// files, counts as missing.
    pub(crate) async fn release(&self, tag: &str) -> Result<Release, String> {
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
            return Err(refused(status));
        }
        let unreadable =
            |reason: String| format!("GitHub's answer for release {tag} cannot be read ({reason})");
        let body = response
            .bytes()
            .await
            .map_err(|error| unreadable(chain(&error)))?;
        let release: Release =
            serde_json::from_slice(&body).map_err(|error| unreadable(error.to_string()))?;
        if release.draft || !has_build_files(&release) || release.tag_name != tag {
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
/// Face). A release build follows the computer's proxy settings, through
/// reqwest's `system-proxy` (spec R-7): the `HTTPS_PROXY`, `HTTP_PROXY`,
/// `ALL_PROXY` and `NO_PROXY` variables, else Windows' Internet settings.
/// Test builds (any build with debug assertions, R-41) use no proxy, so a
/// test never reads the computer's proxy settings (spec R-42;
/// OVERNIGHT-DECISIONS.md 143).
pub(crate) fn outside_client() -> reqwest::ClientBuilder {
    let builder = Client::builder();
    if cfg!(debug_assertions) {
        builder.no_proxy()
    } else {
        builder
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
fn no_release(tag: &str) -> String {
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

/// The build file of `release` for the `<system>` part `system`
/// (S-13.7): `llama-<tag>-bin-<system>.zip`.
pub(crate) fn pick<'a>(release: &'a Release, system: &str) -> Option<&'a Asset> {
    let name = format!("llama-{}-bin-{system}.zip", release.tag_name);
    release.assets.iter().find(|asset| asset.name == name)
}

#[cfg(test)]
#[path = "github-tests.rs"]
mod tests;
