//! S-23.9 step 3: the provider asked once, within the time limit.
//!
//! `GET <base_url>/web/search` with the key only in the header
//! `X-Subscription-Token` (marked sensitive, so it is never shown) and
//! Brave's query parameters `q`, `count`, and `freshness`, `safesearch`,
//! `country` and `search_lang` when they have a value, and always
//! `extra_snippets=true`, without which Brave sends no extra snippets
//! (decision 531). `count` is three
//! times the results wanted, at most `max_count` and at most
//! [`PROVIDER_MOST`] (owner question 1). The whole call, connecting,
//! sending and reading the answer, is given up after [`SEARCH_LIMIT`];
//! connecting may take at most [`CONNECT_LIMIT`] of it (decision 489); at
//! most [`ANSWER_LIMIT`] of the answer is read (decision 490).
//!
//! Redirects are followed here by online chat's rule (decision 489,
//! S-16.12, S-16.24): the key goes only to `base_url`'s own place, and once
//! a redirect leaves it the key is not sent again for that search; a
//! redirect to an address S-16.24 refuses, or to another server on this
//! computer or the home network, is not followed; at most 20 are followed.
//!
//! Failures ([`super::failure`]), every message starting `web_search: ` and
//! never holding the key or the address asked (S-3.15): not reached, broken
//! off, too slow, a redirect not followed or too many, 502
//! `upstream_transport`; an answer that is not the provider's JSON, larger
//! than the cap, or a redirect with no address to follow, 502
//! `upstream_protocol`; the provider's own error answer, its status and
//! message as S-4.18 says.

use std::time::Duration;

use axum::http::{HeaderValue, StatusCode};
use reqwest::Url;

use super::answer::{self, Found};
use super::failure::{broke_off, protocol, provider_error, transport};
use super::request::Prepared;
use crate::chat::online::allowed;
use crate::chat::upstream::read_bounded;
use crate::download::hub::{MAX_REDIRECTS, redirect, same_place};
use crate::http::error::{ApiError, ErrorType};
use crate::settings::web_search::WebSearch;
use crate::startup::causes;

/// The header that carries the key.
const TOKEN: &str = "x-subscription-token";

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
        // Brave sends a result's extra snippets only when asked (decision
        // 531, SPEC-QUESTIONS.md row 55).
        query.append_pair("extra_snippets", "true");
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
        .header(TOKEN, token)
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
        let reply = follow(client, &settings.base_url, request).await?;
        let status = reply.status();
        if !status.is_success() {
            return Err(provider_error(reply, key).await);
        }
        let body = read_bounded(reply, ANSWER_LIMIT + 1)
            .await
            .map_err(broke_off)?;
        if body.len() > ANSWER_LIMIT {
            return Err(protocol("the answer is larger than 8 MiB"));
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

/// Whether a redirect to `next` may carry the key, from a provider at
/// `base`: inside `base`'s place (S-16.12, decision 489); the 502 when the
/// redirect is not followed at all (an address S-16.24 refuses, or another
/// server on this computer or the home network, decision 439).
pub(super) fn inside(base: Option<&Url>, next: &Url) -> Result<bool, ApiError> {
    if !allowed(base, next) {
        return Err(transport(
            "the search provider redirected to an address that is not allowed",
        ));
    }
    Ok(base.is_some_and(|base| same_place(base, next)))
}

/// Sends `first`, following redirects by online chat's rule: the answer
/// that is not a redirect. The key `first` carries goes along only while
/// each address is inside `base_url`'s place.
async fn follow(
    client: &reqwest::Client,
    base_url: &str,
    first: reqwest::Request,
) -> Result<reqwest::Response, ApiError> {
    let base = Url::parse(base_url).ok();
    let token = first.headers().get(TOKEN).cloned();
    let mut url = first.url().clone();
    let mut request = first;
    let mut carry = true;
    for _ in 0..=MAX_REDIRECTS {
        let reply = client.execute(request).await.map_err(|error| {
            transport(&format!(
                "could not reach the search provider: {}",
                causes(&error.without_url())
            ))
        })?;
        let status = reply.status();
        let Some(next) = redirect(&url, &reply) else {
            if status.is_redirection() {
                return Err(protocol(&format!(
                    "the search provider answered {}, a redirect with no address to follow",
                    status.as_u16()
                )));
            }
            return Ok(reply);
        };
        // Checked on every hop, also once the key is no longer sent.
        let place = inside(base.as_ref(), &next)?;
        carry = carry && place;
        let mut again = client.get(next.clone());
        if let Some(token) = token.clone().filter(|_| carry) {
            again = again.header(TOKEN, token);
        }
        request = again
            .build()
            .map_err(|error| transport(&causes(&error.without_url())))?;
        url = next;
    }
    Err(transport(&format!("more than {MAX_REDIRECTS} redirects")))
}

#[cfg(test)]
#[path = "ask-tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "ask-failure-tests.rs"]
mod failure_tests;
