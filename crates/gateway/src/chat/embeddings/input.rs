//! S-15.31's checks on an embeddings request, made before any model is
//! chosen, set up or loaded; the first problem is the answer.

use serde_json::{Map, Value};

use crate::http::error::ApiError;

/// The message of an `input` that is neither text nor a list.
const NOT_TEXT_OR_LIST: &str = "'input' must be a string or array.";

/// The message of a missing or empty `input`.
const REQUIRED: &str = "'input' is required for embeddings.";

/// The message of an item that is not non-empty text or tokens.
const BAD_ITEM: &str = "'input' must be a non-empty string or an array of non-empty strings.";

/// Checks `input`, `encoding_format` and `truncate` of `request`.
pub(super) fn check(request: &Map<String, Value>) -> Result<(), ApiError> {
    match request.get("input") {
        None | Some(Value::Null) => return Err(ApiError::malformed(REQUIRED)),
        Some(Value::String(text)) if text.is_empty() => {
            return Err(ApiError::malformed(REQUIRED));
        }
        Some(Value::String(_)) => {}
        Some(Value::Array(items)) => items_ok(items)?,
        Some(_) => return Err(ApiError::malformed(NOT_TEXT_OR_LIST)),
    }
    match request.get("encoding_format") {
        None | Some(Value::Null) => {}
        Some(Value::String(format)) if format == "float" || format == "base64" => {}
        Some(_) => {
            return Err(ApiError::malformed(
                "'encoding_format' must be 'float' or 'base64'.",
            ));
        }
    }
    match request.get("truncate") {
        None | Some(Value::Bool(_)) => Ok(()),
        Some(_) => Err(ApiError::malformed("'truncate' must be a boolean.")),
    }
}

/// The items of a list `input`: a list of whole numbers is one item of
/// tokens; otherwise each element must be non-empty text or a non-empty
/// list of whole numbers.
fn items_ok(items: &[Value]) -> Result<(), ApiError> {
    if items.is_empty() {
        return Err(ApiError::malformed(REQUIRED));
    }
    if items.iter().all(is_whole) {
        return Ok(());
    }
    let fine = |item: &Value| match item {
        Value::String(text) => !text.is_empty(),
        Value::Array(tokens) => !tokens.is_empty() && tokens.iter().all(is_whole),
        _ => false,
    };
    if items.iter().all(fine) {
        Ok(())
    } else {
        Err(ApiError::malformed(BAD_ITEM))
    }
}

/// Whether `value` is a whole number.
fn is_whole(value: &Value) -> bool {
    value.is_i64() || value.is_u64()
}
