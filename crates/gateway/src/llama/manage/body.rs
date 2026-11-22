//! Reading the bodies of the install route (S-13.42) and the update route
//! (S-13.25): empty, or a JSON object holding only the route's keys, its
//! flags `true` or `false` and its `backend` one the Gateway knows
//! (S-13.6). The switch route reads its own (S-13.32), since its refusals
//! have other words.

use serde_json::{Map, Value};

use crate::http::error::ApiError;
use crate::llama::choose;

/// The body's fields: none for an empty body. Refused (400
/// `malformed_request`) when it is not JSON, not an object, or holds a key
/// other than `keys`.
pub(crate) fn read(bytes: &[u8], keys: &[&str]) -> Result<Map<String, Value>, ApiError> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Map::new());
    }
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|error| ApiError::malformed(format!("Invalid JSON in request body: {error}")))?;
    let Value::Object(object) = value else {
        return Err(ApiError::malformed("the body must be a JSON object"));
    };
    if let Some(other) = object.keys().find(|key| !keys.contains(&key.as_str())) {
        return Err(ApiError::malformed(format!(
            "unknown field `{other}`; expected {}",
            listed(keys)
        )));
    }
    Ok(object)
}

/// `keys` as words: `a, b or c`.
fn listed(keys: &[&str]) -> String {
    match keys.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
    }
}

/// The flag `name`: `false` when left out.
pub(crate) fn flag(object: &Map<String, Value>, name: &str) -> Result<bool, ApiError> {
    match object.get(name) {
        None => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(ApiError::malformed(format!(
            "`{name}` must be true or false"
        ))),
    }
}

/// `backend`, checked as a backend someone may ask for (S-13.6); `None`
/// when left out. A value that is not a string is refused first, so its
/// words do not say "unknown backend".
pub(crate) fn backend(object: &Map<String, Value>) -> Result<Option<String>, ApiError> {
    match object.get("backend") {
        None => Ok(None),
        Some(Value::String(backend)) => choose::check_name(backend)
            .map(Some)
            .map_err(ApiError::malformed),
        Some(_) => Err(ApiError::malformed("`backend` must be a string")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s13_25_s13_42_keys_are_listed_in_words() {
        assert_eq!(listed(&["a"]), "a");
        assert_eq!(listed(&["a", "b", "c"]), "a, b or c");
        let other = read(br#"{"x": 1}"#, &["backend", "force", "confirm_large"]).unwrap_err();
        assert_eq!(
            other.object()["message"],
            "unknown field `x`; expected backend, force or confirm_large"
        );
    }
}
