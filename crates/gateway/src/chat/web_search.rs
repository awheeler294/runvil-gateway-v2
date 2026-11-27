//! Web search, `POST /v1/tools/web_search` (feature 31; C-6.1, C-6.2,
//! S-23.9), under `chat` beside the online relay whose limits and error
//! rules it shares (decision 487).
//!
//! The route ([`route`], [`routes`], milestone 16.27): 404 `not_found`
//! without a `[tools.web_search]` section (C-6.2); the request's checks and
//! its defaults (S-23.9 steps 1 and 2, [`request`], milestone 16.25),
//! 400 `malformed_request`; 503 `upstream_unavailable` with no key in
//! effect; the provider asked once within 25 seconds (step 3, [`ask`]);
//! Brave's answer read field by field ([`answer`]) and its results
//! cleaned (step 4, [`clean`] and [`text`]) into C-6.1's reply
//! (milestone 16.26). The provider's failures, its own error message
//! (S-4.18) and redirects ([`failure`], [`ask`], milestone 16.28); a caller
//! going away drops the route's future, and with it the call to the
//! provider. The search in effect ([`Search`]) is set at start-up and
//! replaced at each apply, from [`crate::settings::web_search`].
//!
//! Not built yet: reading each result's title, description, age, extra
//! snippets and site name from Brave's answer (their names wait for the
//! owner's question 2).

pub(crate) mod answer;
mod ask;
pub(crate) mod clean;
mod failure;
pub(crate) mod request;
mod route;
mod routes;
pub(crate) mod text;

use std::sync::{Arc, PoisonError, RwLock};

use crate::settings::web_search::WebSearch;

/// The search in effect and the client that asks its provider; one per
/// Gateway, in the chat relay.
#[derive(Debug)]
pub(crate) struct Search {
    /// The client for the provider: the system's proxy settings, no
    /// compression asked for, connecting within 10 seconds (decision 489),
    /// redirects followed by [`ask`] itself, by online chat's rule.
    client: reqwest::Client,
    /// The search `[tools.web_search]` sets up, with its key in effect;
    /// `None` without the section. Replaced whole at apply (S-2.9).
    in_effect: RwLock<Option<Arc<WebSearch>>>,
}

impl Search {
    /// No search yet.
    pub(crate) fn new() -> Result<Self, String> {
        let client = crate::llama::github::outside_client()
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .no_zstd()
            .connect_timeout(ask::CONNECT_LIMIT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| format!("cannot make an HTTP client ({error})"))?;
        Ok(Self {
            client,
            in_effect: RwLock::new(None),
        })
    }

    /// The search in effect, if any.
    pub(crate) fn get(&self) -> Option<Arc<WebSearch>> {
        self.in_effect
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Uses `search` from the next request on.
    pub(crate) fn set(&self, search: Option<WebSearch>) {
        *self
            .in_effect
            .write()
            .unwrap_or_else(PoisonError::into_inner) = search.map(Arc::new);
    }
}
