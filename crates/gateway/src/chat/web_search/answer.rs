//! Brave's answer, read field by field (decision 493), so one bad result
//! never breaks the list: a JSON object is Brave's; no `web` or no
//! `web.results` list means no results; a result with no `url` text is
//! dropped; anything that is not a JSON object is 502 `upstream_protocol`.
//!
//! Not read yet: Brave's names for each result's title, description, age,
//! extra snippets and site name are not in the spec, and wait for the
//! owner's question 2 in PLAN-31.md ([`unnamed_fields`]). Until then those
//! fields read as nothing.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "the search route uses it (milestone 16.27)")
)]

use axum::http::StatusCode;
use serde_json::{Map, Value};

use crate::http::error::{ApiError, ErrorType};

/// One result as the provider gave it, before step 4 cleans it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Found {
    /// The link.
    pub(crate) url: String,
    /// The title, when given.
    pub(crate) title: Option<String>,
    /// The description, when given.
    pub(crate) description: Option<String>,
    /// The age, when given.
    pub(crate) age: Option<String>,
    /// The provider's own site name, when given.
    pub(crate) site_name: Option<String>,
    /// The extra snippets that are text, in order.
    pub(crate) extra_snippets: Vec<String>,
}

impl Found {
    /// A result with only its link.
    pub(crate) fn at(url: &str) -> Self {
        Self {
            url: url.to_owned(),
            ..Self::default()
        }
    }
}

/// The results of the provider's answer `body`, or the 502
/// `upstream_protocol` when it is not a JSON object.
pub(crate) fn read(body: &[u8]) -> Result<Vec<Found>, ApiError> {
    let Ok(Value::Object(answer)) = serde_json::from_slice::<Value>(body) else {
        return Err(not_json());
    };
    let results = answer
        .get("web")
        .and_then(|web| web.get("results"))
        .and_then(Value::as_array);
    Ok(results
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter_map(result)
        .collect())
}

/// One result of `web.results`, unless it has no `url` text.
fn result(result: &Map<String, Value>) -> Option<Found> {
    let url = result.get("url")?.as_str()?;
    Some(unnamed_fields(result, Found::at(url)))
}

/// WAITS FOR THE OWNER'S QUESTION 2 (PLAN-31.md): reading each result's
/// title, description, age, extra snippets and site name. The spec does
/// not name Brave's fields for them, and they are not guessed; until the
/// names are known, `found` is given back with none of them.
fn unnamed_fields(_result: &Map<String, Value>, found: Found) -> Found {
    found
}

/// The 502 `upstream_protocol` for an answer that is not Brave's JSON.
fn not_json() -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        ErrorType::Server,
        "upstream_protocol",
        "web_search: the answer is not the provider's JSON",
    )
}

#[cfg(test)]
#[path = "answer-tests.rs"]
mod tests;
