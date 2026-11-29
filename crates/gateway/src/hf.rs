//! Hugging Face through the Gateway (S-17): searching its models
//! (`GET /admin/hf/search`, S-17.13), a model's page and its model card
//! (`GET /admin/hf/model/{owner}/{name}` and `.../readme`, S-17.14, the
//! card in [`readme`]) and a repo's versions with their sizes and what is
//! already on the computer (`GET /admin/hf/model/{owner}/{name}/versions`,
//! S-17.17). Its routes are in [`routes`]. Checking a token (`POST
//! /admin/hf/token/validate`, S-17.9, S-17.10) is in [`validate`], with
//! what it remembers, in memory only. The relay (`GET` and `HEAD
//! /admin/hf/relay/{tag}/{path}`, S-17.11, S-17.12) is in [`relay`].
//!
//! Every request to Hugging Face carries the token of S-17.5 ([`Hf::token`]):
//! the caller's `X-Runvil-HF-Token` header; else, for the sign-in cookie
//! (the owner's page), the Gateway's own token; else none, so a program
//! holding the key never borrows the owner's token (S-3.8). The token goes
//! only to the Hugging Face address (S-17.4, [`crate::download::hub`]) and
//! is never kept or logged (S-3.15). All requests share one HTTP client
//! (15 seconds to connect, 60 seconds for each read, S-17.3). Search and
//! model pages are passed back as Hugging Face sent them ([`upstream`]),
//! within the spec's 30 seconds in all ([`LIMIT`]). Answers are outside
//! input: bodies are read up to size limits far above any real answer, so
//! a huge or broken answer is an error answer, never an exhausted Gateway
//! (OVERNIGHT-DECISIONS.md, entries 31 and 32). Nothing is kept between
//! requests, except the token check's answers and limits (S-17.10).

pub(crate) mod names;
pub(crate) mod own_token;
pub(crate) mod question;
mod readme;
mod relay;
mod routes;
mod search;
pub(crate) mod token;
mod upstream;
mod validate;
pub(crate) mod versions;

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use axum::http::HeaderMap;
use reqwest::Client;

use crate::download::hub;
use crate::download::list::{Advice, RepoFile};
use crate::http::error::ApiError;
use crate::http::registry::Credential;
use crate::http::registry::operation::{Parameter, secret};
use crate::library::shared::Shared;
pub(crate) use own_token::OwnToken;

/// How long a search, a model page or a model card may take in all
/// (S-17.13, S-17.14).
pub(crate) const LIMIT: Duration = Duration::from_secs(30);

/// The header a caller sends its own Hugging Face token in (S-17.5).
const TOKEN_HEADER: &str = "x-runvil-hf-token";

/// The token header in the OpenAPI document (E-2.1), for each route that
/// reads it (S-3.8, S-18.13): a secret, so marked `writeOnly`.
pub(crate) const TOKEN_PARAMETER: Parameter = Parameter {
    name: "X-Runvil-HF-Token",
    description: "The caller's own Hugging Face token, for gated or private models; at most 512 characters. Without it, only the Settings page signed in with its cookie uses the Gateway's saved token.",
    required: false,
    schema: secret,
    example: "hf_example",
};

/// The longest token header, in characters, as sent (S-17.5).
const MAX_TOKEN_CHARS: usize = 512;

/// The version list's disk work, by repo and file list.
type DiskWork = Shared<(String, Vec<RepoFile>), versions::VersionList>;

/// Hugging Face as the routes reach it; one per Gateway.
pub(crate) struct Hf {
    /// `[hf] base_url`.
    base_url: String,
    /// The Gateway's own token, for the sign-in cookie only (S-3.8),
    /// swapped at apply (S-2.25).
    own_token: OwnToken,
    /// The models folder, where the version list looks for copies.
    models_dir: PathBuf,
    /// The Hugging Face cache in use, only read, where the version list
    /// also looks for copies (S-17.18); none when it is refused.
    cache: Option<PathBuf>,
    /// How long a search, a model page or a model card may take in all.
    limit: Duration,
    /// The one HTTP client every request uses.
    client: Client,
    /// The version list's disk work, one at a time per repo and list.
    disk: DiskWork,
    /// The token check's memory and limits (S-17.10).
    checks: validate::Checks,
    /// The relay, with this start's tag (S-17.11, S-4.15).
    relay: relay::Relay,
}

impl fmt::Debug for Hf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hf")
            .field("base_url", &self.base_url)
            .field("models_dir", &self.models_dir)
            .field("limit", &self.limit)
            .finish_non_exhaustive()
    }
}

impl Hf {
    /// Hugging Face at `base_url`, with the Gateway's own token (hidden
    /// from the log by start-up and at apply) and the models folder; or why
    /// its HTTP client could not be made.
    pub(crate) fn new(
        base_url: String,
        own_token: OwnToken,
        models_dir: PathBuf,
    ) -> Result<Self, String> {
        let relay = relay::Relay::new(&base_url)?;
        Ok(Self {
            relay,
            base_url,
            own_token,
            models_dir,
            cache: None,
            limit: LIMIT,
            client: hub::client()?,
            disk: Shared::new(),
            checks: validate::Checks::default(),
        })
    }

    /// The same, with the Hugging Face cache `hf_cache` in use (already
    /// checked readable, S-2.18, S-2.19), where the version list also
    /// counts copies (S-17.18).
    #[must_use]
    pub(crate) fn with_hf_cache(mut self, hf_cache: Option<PathBuf>) -> Self {
        self.cache = hf_cache;
        self
    }

    /// The Gateway's own token, shared with every other holder: setting it
    /// swaps it for all (S-2.25).
    pub(crate) fn own_token(&self) -> OwnToken {
        self.own_token.clone()
    }

    /// `/health`'s `hf_relay` (S-4.15): `None` while the Hugging Face
    /// address in use is exactly Hugging Face's own, else the relay's path
    /// with this start's tag. Downloads from ModelScope are not built
    /// (S-17.1), so the address in use is always `[hf] base_url`.
    pub(crate) fn relay_path(&self) -> Option<String> {
        (self.base_url != crate::settings::DEFAULT_HF_BASE_URL).then(|| self.relay.path())
    }

    /// Hugging Face for a request sending `token`, through the shared
    /// client.
    fn hub(&self, token: Option<&str>) -> hub::Hub {
        hub::Hub::with_client(self.client.clone(), &self.base_url, token)
    }

    /// The token a request with `headers`, let in by `credential`, uses
    /// (S-17.5), or S-17.5's 400 for a bad header.
    pub(crate) fn token(
        &self,
        headers: &HeaderMap,
        credential: Option<&Credential>,
    ) -> Result<Option<String>, ApiError> {
        Ok(Whose::of(headers, credential)?.token(&self.own_token))
    }
}

/// Whose Hugging Face token a request uses (S-3.8, S-17.5, S-18.13). Its
/// `Debug` never shows the caller's token (S-3.15).
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Whose {
    /// The caller's own, from its `X-Runvil-HF-Token` header.
    Caller(String),
    /// The Gateway's own (the sign-in cookie), read when it is used, so
    /// one applied meanwhile counts (S-2.25).
    Own,
    /// None (the key, or no credential).
    Nobody,
}

impl fmt::Debug for Whose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Caller(_) => "Caller(<hidden>)",
            Self::Own => "Own",
            Self::Nobody => "Nobody",
        })
    }
}

impl Whose {
    /// Whose token a request with `headers`, let in by `credential`, uses:
    /// the caller's non-empty header, else the Gateway's own for the
    /// sign-in cookie, else none; or S-17.5's 400 for a bad header.
    pub(crate) fn of(
        headers: &HeaderMap,
        credential: Option<&Credential>,
    ) -> Result<Self, ApiError> {
        if let Some(token) = caller_token(headers)? {
            return Ok(Self::Caller(token));
        }
        Ok(match credential {
            Some(Credential::Cookie) => Self::Own,
            _ => Self::Nobody,
        })
    }

    /// The token itself now, the Gateway's own read from `own`.
    pub(crate) fn token(&self, own: &OwnToken) -> Option<String> {
        match self {
            Self::Caller(token) => Some(token.clone()),
            Self::Own => own.get(),
            Self::Nobody => None,
        }
    }

    /// The advice ending a download's refusal of access: the header's for
    /// a caller's own token (S-18.4), else S-17.3's.
    pub(crate) fn advice(&self) -> Advice {
        match self {
            Self::Caller(_) => Advice::Header,
            Self::Own | Self::Nobody => Advice::Settings,
        }
    }
}

/// The caller's own token: the `X-Runvil-HF-Token` header with surrounding
/// spaces removed, when it is not empty; S-17.5's 400 when the header is
/// not text or is longer than 512 characters as sent.
fn caller_token(headers: &HeaderMap) -> Result<Option<String>, ApiError> {
    let Some(value) = headers.get(TOKEN_HEADER) else {
        return Ok(None);
    };
    let text = std::str::from_utf8(value.as_bytes())
        .ok()
        .filter(|text| text.chars().count() <= MAX_TOKEN_CHARS)
        .ok_or_else(|| {
            ApiError::malformed(
                "The X-Runvil-HF-Token header must be text of at most 512 characters.",
            )
        })?;
    let token = text.trim();
    Ok((!token.is_empty()).then(|| token.to_owned()))
}

#[cfg(test)]
#[path = "hf-tests.rs"]
mod tests;
