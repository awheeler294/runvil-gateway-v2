//! The fake GitHub (`fake-github`): llama.cpp's official releases, or
//! another repo's (`cloudflare/cloudflared`'s, S-3.21), reached by the
//! Gateway through `RUNVIL_GITHUB_API_URL` (S-13.3, S-13.4, S-13.7, S-13.8,
//! S-13.11).
//!
//! Started by a test with `--root <folder> [--port <port>]`. The settings file
//! `<folder>/fake-github.json` ([`GithubConfig`]), read at every request,
//! lists the releases and their files (files the test put in the folder). It
//! answers only for its repo, `ggml-org/llama.cpp` unless the settings name
//! another, as GitHub's API does:
//!
//! - `GET /repos/ggml-org/llama.cpp/releases[?per_page=<n>&page=<n>]`: the
//!   releases in the settings' order (newest first, as GitHub lists them),
//!   with a `Link` header part marked `rel="next"` when there are more.
//! - `GET /repos/ggml-org/llama.cpp/releases/tags/<tag>`: one release.
//! - `GET /repos/ggml-org/llama.cpp/releases/latest`: the first release that
//!   is neither a draft nor a prerelease, as GitHub's latest is.
//! - `GET` and `HEAD /ggml-org/llama.cpp/releases/download/<tag>/<name>`: a
//!   release file (the address each file's `browser_download_url` gives).
//!
//! Each release has `tag_name`, `name`, `draft`, `prerelease`, `created_at`,
//! `published_at`, `body` and `assets`; each file `name`, `size`,
//! `content_type`, `state`, `digest` (`sha256:<hex>` of the file, or null, or
//! wrong, as chosen) and `browser_download_url`. A file may be sent slowly
//! (`bytes_per_second`), so a test can watch a download's progress. A file
//! listed without a file on disk is a missing file (404 when fetched). With
//! `redirect_downloads`,
//! downloads answer 302 to an assets host on a second port of `127.0.0.1`
//! (`/release-assets/<tag>/<name>`, with ranges), as GitHub sends release
//! files to its release-assets host. List pages carry `rel="next"` and
//! `rel="last"` parts while more pages follow. [`Rule`]s give any other
//! status, such as a rate limit (403 with `X-RateLimit-Remaining: 0`, or 429
//! with `Retry-After`). Every request is recorded in
//! `<folder>/requests.jsonl` before it is answered.

mod server;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::{Deserialize, Serialize};

use crate::FakeError;
use crate::rule::Rule;

/// The settings file's name, in the root folder.
pub const CONFIG_FILE: &str = "fake-github.json";
/// The repo the fake has releases for, unless the settings name another.
pub const REPO: &str = "ggml-org/llama.cpp";

/// The fake GitHub's settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GithubConfig {
    /// The repo the releases are of, `owner/name`; [`REPO`] when left out.
    pub repo: Option<String>,
    /// The releases, newest first.
    pub releases: Vec<Release>,
    /// Chosen answers, checked before anything else, in order.
    pub rules: Vec<Rule>,
    /// Answer file downloads with a 302 to a second address, an assets host
    /// on another port of `127.0.0.1`, as GitHub sends release files to its
    /// release-assets host; the assets host serves the bytes with the same
    /// ranges.
    pub redirect_downloads: bool,
}

/// One release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Release {
    /// Its tag, such as `b6000`.
    pub tag_name: String,
    /// Its title; the tag when left out.
    pub name: Option<String>,
    /// Whether it is a draft.
    pub draft: bool,
    /// Whether it is marked as a prerelease (llama.cpp's `b<number>`
    /// releases are, S-13.4).
    pub prerelease: bool,
    /// When it was published, such as `2026-11-01T12:00:00Z`.
    pub published_at: String,
    /// Its release notes.
    pub body: String,
    /// Its files.
    pub assets: Vec<Asset>,
}

impl Default for Release {
    fn default() -> Self {
        Self {
            tag_name: String::new(),
            name: None,
            draft: false,
            prerelease: true,
            published_at: "2026-11-01T12:00:00Z".to_owned(),
            body: String::new(),
            assets: Vec::new(),
        }
    }
}

/// One release file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Asset {
    /// Its name, such as `llama-b6000-bin-win-vulkan-x64.zip`.
    pub name: String,
    /// The file it serves, relative to the root folder. Left out, or not
    /// there: listed, but 404 when fetched.
    pub file: Option<PathBuf>,
    /// The size listed; the file's own size when left out (0 without one).
    pub size: Option<u64>,
    /// The `digest` listed: left out, `sha256:<hex>` of the file; `"none"`,
    /// null; `"wrong"`, the digest of other bytes; any other text, that text.
    pub digest: Option<String>,
    /// Send the file at about this many bytes a second, so a test can watch
    /// a download's progress; at full speed when left out.
    pub bytes_per_second: Option<u64>,
}

impl Asset {
    /// A file served from `file` (relative to the root folder) with its own
    /// size and digest.
    #[must_use]
    pub fn new(name: &str, file: &str) -> Self {
        Self {
            name: name.to_owned(),
            file: Some(PathBuf::from(file)),
            ..Self::default()
        }
    }
}

/// The program's entry point; `args` is its command line without its name.
pub fn main(args: impl Iterator<Item = OsString>) -> ExitCode {
    crate::http::run_web("fake-github", args, server::app)
}

/// Writes the settings file in `root`.
///
/// # Errors
///
/// When it cannot be written.
pub fn write_config(root: &Path, config: &GithubConfig) -> Result<(), FakeError> {
    crate::write_json(&root.join(CONFIG_FILE), config)
}
