//! Disconnecting (S-16.28): the connection, the models only it serves and
//! the aliases naming them, taken out of the settings. Split from
//! `endpoints.rs` to keep it under 500 lines.

use serde_json::{Map, Value};

use super::{put, take, text};
use crate::http::error::ApiError;

/// What a disconnect removed (S-16.28).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Removed {
    /// The connection's `id`.
    pub(crate) endpoint: String,
    /// The models only it served, by name.
    pub(crate) models: Vec<String>,
    /// The aliases naming a removed model, by name.
    pub(crate) aliases: Vec<String>,
}

/// Removes the connection `id` from `doc` (S-16.28): its entry (its key
/// goes with it), every model only it serves (one that names others keeps
/// them), and every alias naming a removed model.
///
/// # Errors
///
/// 404 `endpoint_not_found` when there is no such connection.
pub(crate) fn disconnect(doc: &mut Map<String, Value>, id: &str) -> Result<Removed, ApiError> {
    let mut endpoints = take(doc, "endpoint");
    let before = endpoints.len();
    endpoints.retain(|item| item.get("id").and_then(Value::as_str) != Some(id));
    let gone = endpoints.len() < before;
    put(doc, "endpoint", endpoints);
    if !gone {
        return Err(not_found(id));
    }
    let mut removed = Removed {
        endpoint: id.to_owned(),
        ..Removed::default()
    };
    let mut models = take(doc, "model");
    models.retain_mut(|model| {
        let Some(model) = model.as_object_mut() else {
            return true;
        };
        let Some(Value::Array(named)) = model.get_mut("endpoints") else {
            return true;
        };
        let had = named.len();
        named.retain(|named| named.as_str() != Some(id));
        if named.is_empty() && had > 0 {
            let name = text(model, "name").unwrap_or_default().to_owned();
            removed.models.push(name);
            return false;
        }
        true
    });
    put(doc, "model", models);
    let mut aliases = take(doc, "alias");
    aliases.retain(|alias| {
        let points = alias.get("model").and_then(Value::as_str).map(str::trim);
        let gone =
            points.is_some_and(|model| removed.models.iter().any(|name| name.trim() == model));
        if gone {
            let name = alias
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            removed.aliases.push(name.to_owned());
        }
        !gone
    });
    put(doc, "alias", aliases);
    Ok(removed)
}

/// 404 `endpoint_not_found` (S-16.28).
pub(crate) fn not_found(id: &str) -> ApiError {
    ApiError::new(
        axum::http::StatusCode::NOT_FOUND,
        crate::http::error::ErrorType::InvalidRequest,
        "endpoint_not_found",
        format!("no endpoint `{id}`"),
    )
    .structured()
}
