//! The fake provider's web search (feature 31): `GET <any>/web/search`, as
//! the Gateway asks Brave Search (S-23.9 step 3).
//!
//! It answers `{"web": {"results": [...]}}` with the results the test
//! chose ([`SearchConfig`]), each any JSON the test likes, so the fake
//! names none of Brave's result fields. A `count` above 20 is refused, as
//! Brave refuses it, with 422; the refusal's body is the fake's own shape.

use axum::response::Response;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::http::{Received, json as json_answer};

/// The most results Brave lets a search ask for.
const MOST: u64 = 20;

/// What `GET <any>/web/search` answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SearchConfig {
    /// The results, in order, in `web.results`.
    pub results: Vec<Value>,
}

/// Whether `received` is a web search.
pub(super) fn asked(received: &Received) -> bool {
    received.method == "GET" && received.path.ends_with("/web/search")
}

/// The answer to the web search `received`.
pub(super) fn answer(config: &SearchConfig, received: &Received) -> Response {
    let count = received
        .query_value("count")
        .and_then(|count| count.parse::<u64>().ok());
    if count.is_some_and(|count| count > MOST) {
        return json_answer(
            422,
            &json!({"error": {"message": format!("fake-provider: count must be at most {MOST}")}}),
        );
    }
    json_answer(200, &json!({"web": {"results": config.results}}))
}
