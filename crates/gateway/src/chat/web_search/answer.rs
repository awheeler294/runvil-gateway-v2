//! Brave's answer, read field by field (decision 493), so one bad result
//! never breaks the list: a JSON object is Brave's; no `web` or no
//! `web.results` list means no results; a result with no `url` text is
//! dropped; anything that is not a JSON object is 502 `upstream_protocol`.
//!
//! Each result's `title`, `description` and `extra_snippets` are read by
//! the names on Brave's web search documentation page (the one S-23.9
//! links; decision 512); its age and Brave's own site name by the names in
//! Brave's web search API reference, `age` and `profile.name` (decision
//! 531, milestone 19.15).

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

/// One result of `web.results`, unless it has no `url` text: its `title`,
/// `description`, `extra_snippets` (the text items), `age` and Brave's own
/// site name `profile.name`. A field that is not text reads as none; with
/// no site name, step 4 gives the link's host (decision 495).
fn result(result: &Map<String, Value>) -> Option<Found> {
    let url = result.get("url")?.as_str()?;
    let text = |name: &str| result.get(name).and_then(Value::as_str).map(str::to_owned);
    let site_name = result
        .get("profile")
        .and_then(|profile| profile.get("name"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let extra_snippets = result
        .get("extra_snippets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    Some(Found {
        title: text("title"),
        description: text("description"),
        age: text("age"),
        site_name,
        extra_snippets,
        ..Found::at(url)
    })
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
