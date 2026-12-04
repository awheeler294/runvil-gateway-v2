//! S-15.43's checks on a rerank body, made before any model is chosen,
//! set up or loaded; the first problem is the answer.

use serde::Deserializer as _;
use serde::de::{IgnoredAny, MapAccess, Visitor};
use serde_json::{Map, Value};

use crate::chat::object_of;
use crate::http::error::ApiError;

/// The names a body may not repeat.
const NAMES: [&str; 4] = ["model", "query", "documents", "top_n"];

/// The body `bytes` as its object, once its fields are checked.
pub(super) fn parse(bytes: &[u8]) -> Result<Map<String, Value>, ApiError> {
    let body = object_of(bytes)?;
    if repeated(bytes) {
        return Err(ApiError::malformed(
            "'model', 'query', 'documents' and 'top_n' may each be given only once.",
        ));
    }
    check(&body)?;
    Ok(body)
}

/// Checks the four fields of `body`.
fn check(body: &Map<String, Value>) -> Result<(), ApiError> {
    let text = |field: &str| body.get(field).and_then(Value::as_str);
    if text("model").is_none_or(str::is_empty) {
        return Err(ApiError::malformed("'model' must be a non-empty string."));
    }
    if text("query").is_none_or(|query| query.trim().is_empty()) {
        return Err(ApiError::malformed("'query' must be a non-empty string."));
    }
    let documents = body.get("documents").and_then(Value::as_array);
    if documents.is_none_or(|list| list.is_empty() || !list.iter().all(Value::is_string)) {
        return Err(ApiError::malformed(
            "'documents' must be a non-empty array of strings.",
        ));
    }
    match body.get("top_n") {
        None => Ok(()),
        Some(wanted) if wanted.is_u64() => Ok(()),
        Some(_) => Err(ApiError::malformed(
            "'top_n' must be a whole number, 0 or more.",
        )),
    }
}

/// Whether the object in `bytes` holds one of [`NAMES`] twice.
fn repeated(bytes: &[u8]) -> bool {
    struct Twice;
    impl<'de> Visitor<'de> for Twice {
        type Value = bool;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("an object")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<bool, A::Error> {
            let mut seen: Vec<String> = Vec::new();
            let mut twice = false;
            while let Some(key) = map.next_key::<String>()? {
                map.next_value::<IgnoredAny>()?;
                if NAMES.contains(&key.as_str()) {
                    twice |= seen.contains(&key);
                    seen.push(key);
                }
            }
            Ok(twice)
        }
    }
    serde_json::Deserializer::from_slice(bytes)
        .deserialize_map(Twice)
        .unwrap_or(false)
}
