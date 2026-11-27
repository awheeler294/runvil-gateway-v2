//! `POST /v1/tools/web_search` (C-6.1, C-6.2, S-23.9), in this order:
//! 404 `not_found` without a `[tools.web_search]` section (C-6.2), before
//! the body is read; the body read as JSON ([`read_json`]: 415 and 413 as
//! for every route) and checked (S-23.9 steps 1 and 2), else 400
//! `malformed_request`; 503 `upstream_unavailable` with no key in effect
//! (S-2.2); then the provider asked once ([`super::ask`]) and its results
//! cleaned into C-6.1's reply ([`super::clean`]). The search in effect is
//! read once per request, so a change at apply is used from the next
//! request on (S-2.9).

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::Value;

use super::Search;
use super::ask::{SEARCH_LIMIT, ask};
use super::clean::{Reply, reply};
use super::request::Asked;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType, json};

/// Answers `POST /v1/tools/web_search`.
pub(super) async fn search(search: &Search, request: Request) -> Response {
    match answer(search, request).await {
        Ok(reply) => json(
            StatusCode::OK,
            serde_json::to_vec(&reply).unwrap_or_default(),
        ),
        Err(error) => error.into_response(),
    }
}

/// C-6.1's reply, or the refusal.
pub(super) async fn answer(search: &Search, request: Request) -> Result<Reply, ApiError> {
    let Some(settings) = search.get() else {
        return Err(not_set_up());
    };
    let (parts, body) = request.into_parts();
    let bytes = read_json(&parts, body).await?;
    let body: Value = serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::malformed("web_search: the body is not valid JSON"))?;
    let prepared = Asked::checked(&body)
        .map_err(ApiError::malformed)?
        .with_defaults(&settings);
    let Some(key) = settings.api_key.as_deref() else {
        return Err(no_key());
    };
    let found = ask(&search.client, &settings, key, &prepared, SEARCH_LIMIT).await?;
    Ok(reply(&prepared, &settings, found))
}

/// The 404 without a `[tools.web_search]` section (C-6.2, C-11.2).
fn not_set_up() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        ErrorType::InvalidRequest,
        "not_found",
        "web_search: web search is not set up: add a [tools.web_search] section to gateway.toml",
    )
}

/// The 503 with no key in effect (S-23.9).
fn no_key() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorType::Server,
        "upstream_unavailable",
        "web_search: no API key is set for the search provider",
    )
}

#[cfg(test)]
#[path = "route-tests.rs"]
mod tests;
