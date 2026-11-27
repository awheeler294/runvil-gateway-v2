//! S-23.9 step 3: the provider asked once, within the time limit.
//!
//! `GET <base_url>/web/search` with the key only in the header
//! `X-Subscription-Token` (marked sensitive, so it is never shown) and
//! Brave's query parameters `q`, `count`, and `freshness`, `safesearch`,
//! `country` and `search_lang` when they have a value. `count` is three
//! times the results wanted, at most `max_count` and at most
//! [`PROVIDER_MOST`] (owner question 1). The whole call, connecting,
//! sending and reading the answer, is given up after [`SEARCH_LIMIT`];
//! connecting may take at most [`CONNECT_LIMIT`] of it (decision 489); at
//! most [`ANSWER_LIMIT`] of the answer is read (decision 490).
//!
//! Failures, every message starting `web_search: ` and never holding the
//! key or the address asked (S-3.15): not reached, broken off or too slow,
//! 502 `upstream_transport`; an answer that is not the provider's JSON, or
//! larger than the cap, 502 `upstream_protocol`. The provider's own error
//! answer keeps its status with S-4.18's codes; its message and redirects
//! come in milestone 16.28 (for now a redirect is not followed and is 502
//! `upstream_transport`).

use std::time::Duration;

use axum::http::{HeaderValue, StatusCode};
use reqwest::Url;

use super::answer::{self, Found};
use super::request::Prepared;
use crate::chat::upstream::{own_error, read_bounded};
use crate::http::error::{ApiError, ErrorType};
use crate::settings::web_search::WebSearch;
use crate::startup::causes;

/// WAITS FOR THE OWNER'S QUESTION 1 (PLAN-31.md): the most results the
/// provider is ever asked for. Brave refuses a search asking for more than
/// 20, so for now (the recommended answer) the provider is never asked for
/// more than 20, whatever `max_count` says. Change this one value if the
/// owner answers otherwise.
pub(super) const PROVIDER_MOST: u32 = 20;

/// How long the whole call may take (S-23.9), so the reply still arrives
/// within the client's 30 seconds (C-6.1).
pub(crate) const SEARCH_LIMIT: Duration = Duration::from_secs(25);

/// How long connecting to the provider may take, inside
/// [`SEARCH_LIMIT`] (decision 489).
pub(crate) const CONNECT_LIMIT: Duration = Duration::from_secs(10);

/// The most of the provider's answer that is read, in bytes (decision 490).
pub(super) const ANSWER_LIMIT: usize = 8 * 1024 * 1024;

/// Brave's `count` for a search wanting `count` results (S-23.9 step 3):
/// three times as many, at most `max_count` and [`PROVIDER_MOST`], at
/// least 1.
pub(super) fn provider_count(count: u32, max_count: u32) -> u32 {
    count
        .saturating_mul(3)
        .min(max_count)
        .clamp(1, PROVIDER_MOST)
}

/// The request asking `settings`' provider for `search` with `key`.
pub(super) fn request(
    client: &reqwest::Client,
    settings: &WebSearch,
    key: &str,
    search: &Prepared,
) -> Result<reqwest::Request, ApiError> {
    let mut url = Url::parse(&format!("{}/web/search", settings.base_url))
        .map_err(|_| transport("the search provider's address cannot be used"))?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("q", &search.query);
        query.append_pair(
            "count",
            &provider_count(search.count, settings.max_count).to_string(),
        );
        for (name, value) in [
            ("freshness", &search.freshness),
            ("safesearch", &search.safesearch),
            ("country", &search.country),
            ("search_lang", &search.search_lang),
        ] {
            if let Some(value) = value.as_deref().filter(|value| !value.is_empty()) {
                query.append_pair(name, value);
            }
        }
    }
    let mut token = HeaderValue::from_str(key).map_err(|_| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorType::Server,
            "upstream_unavailable",
            "web_search: the API key for the search provider cannot be sent in a header",
        )
    })?;
    token.set_sensitive(true);
    client
        .get(url)
        .header("x-subscription-token", token)
        .build()
        .map_err(|error| transport(&causes(&error.without_url())))
}

/// The provider's results for `search`, asked once with `key`, given up
/// after `limit` ([`SEARCH_LIMIT`] on the route).
pub(super) async fn ask(
    client: &reqwest::Client,
    settings: &WebSearch,
    key: &str,
    search: &Prepared,
    limit: Duration,
) -> Result<Vec<Found>, ApiError> {
    let request = request(client, settings, key, search)?;
    let asking = async {
        let reply = client.execute(request).await.map_err(|error| {
            transport(&format!(
                "could not reach the search provider: {}",
                causes(&error.without_url())
            ))
        })?;
        let status = reply.status();
        if status.is_redirection() {
            return Err(transport(
                "the search provider answered with a redirect, which is not followed",
            ));
        }
        if !status.is_success() {
            let said = format!(
                "web_search: the search provider answered {}",
                status.as_u16()
            );
            return Err(own_error(status, said.as_bytes()));
        }
        let body = read_bounded(reply, ANSWER_LIMIT + 1)
            .await
            .map_err(|error| {
                transport(&format!(
                    "the search provider's answer broke off: {}",
                    causes(&error.without_url())
                ))
            })?;
        if body.len() > ANSWER_LIMIT {
            return Err(ApiError::new(
                StatusCode::BAD_GATEWAY,
                ErrorType::Server,
                "upstream_protocol",
                "web_search: the answer is larger than 8 MiB",
            ));
        }
        answer::read(&body)
    };
    tokio::time::timeout(limit, asking)
        .await
        .unwrap_or_else(|_| {
            Err(transport(&format!(
                "the search provider did not answer within {} seconds",
                limit.as_secs()
            )))
        })
}

/// The 502 `upstream_transport` saying `detail`.
fn transport(detail: &str) -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        ErrorType::Server,
        "upstream_transport",
        format!("web_search: {detail}"),
    )
}

#[cfg(test)]
#[path = "ask-tests.rs"]
pub(crate) mod tests;
