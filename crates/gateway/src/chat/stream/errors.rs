//! The model server's own error events in the contract's shape (S-8.8).

use serde_json::{Map, Value};

/// `event` with its data `data` in the contract's shape, when it is the
/// model server's error event (S-8.8); `None` otherwise. Its other lines
/// keep their places, and its data becomes one line.
pub(super) fn error_event(event: &[u8], data: &str) -> Option<Vec<u8>> {
    let Ok(Value::Object(mut object)) = serde_json::from_str::<Value>(data) else {
        return None;
    };
    let error = object.get_mut("error")?;
    *error = contract_error(error);
    let mut out = String::new();
    let mut placed = false;
    for line in String::from_utf8_lossy(event).lines() {
        if line.is_empty() {
            continue;
        }
        if line.starts_with("data:") {
            if !placed {
                out.push_str("data: ");
                out.push_str(&Value::Object(object.clone()).to_string());
                out.push('\n');
                placed = true;
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push('\n');
    Some(out.into_bytes())
}

/// The model server's error object `error` in the contract's shape
/// (S-8.8): its own message, `type` and `code` by S-4.18's rule read from
/// its numeric `code` (else its `type`), its other fields kept.
pub(super) fn contract_error(error: &Value) -> Value {
    let mut object = match error {
        Value::Object(object) => object.clone(),
        other => {
            let mut object = Map::new();
            object.insert("message".to_owned(), other.clone());
            object
        }
    };
    let numeric = object.get("code").and_then(Value::as_u64);
    let named = object.get("type").and_then(Value::as_str);
    let (kind, code) = match (numeric, named) {
        (Some(429), _) => ("rate_limit_error", "upstream_rate_limited"),
        (Some(401 | 403), _) => ("authentication_error", "upstream_client_error"),
        (Some(400..=499), _)
        | (None, Some("invalid_request_error" | "exceed_context_size_error")) => {
            ("invalid_request_error", "upstream_client_error")
        }
        _ => ("server_error", "upstream_error"),
    };
    let message = match object.get("message") {
        Some(Value::String(message)) => message.clone(),
        Some(other) => other.to_string(),
        None => error.to_string(),
    };
    object.insert("message".to_owned(), Value::String(message));
    object.insert("type".to_owned(), Value::String(kind.to_owned()));
    object.insert("code".to_owned(), Value::String(code.to_owned()));
    Value::Object(object)
}
