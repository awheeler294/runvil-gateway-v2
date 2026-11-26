//! One connection read and changed (E-1.10; feature 29a, part 29a-2 c):
//! the connection as the routes show it, and a merge patch of its keys
//! (RFC 7396) made on the settings as a resource route sees them (E-1.6,
//! decision 467):
//!
//! - `id` cannot change (400); a new `base_url` is checked as S-16.24
//!   says for a route (400), spaces around it trimmed.
//! - The rest is the staging's, as for `PUT /admin/config` (S-2.7): a
//!   new `base_url` clears the key unless the same write carries new key
//!   text (D-78), and a header sent as `"***"` is kept only at the same
//!   address; `protocol` and `headers` changes keep the key; a key or
//!   header set to null is removed.

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::views::EndpointView;
use super::{check_address, malformed, pointer, remove::not_found, text};
use crate::http::error::ApiError;
use crate::settings::resources::merge_patch;
use crate::settings::resources::named::Pending;
use crate::settings::stage::review::rows::Change;
use crate::settings::view::secrets::Status;

/// One connection with its headers (values shown as `"***"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "EndpointDetail")]
pub(crate) struct Detail {
    /// The fields of the endpoint list's rows.
    #[serde(flatten)]
    pub(super) view: EndpointView,
    /// The headers sent with every request, each value as `"***"`.
    pub(super) headers: Map<String, Value>,
}

/// One connection as it will be once applied, with how it differs from
/// what runs (E-1.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "EndpointItem")]
pub(crate) struct Item {
    /// The connection.
    #[serde(flatten)]
    pub(super) detail: Detail,
    /// How it differs from what runs: added, changed, removed, or null
    /// when it runs as it is.
    pub(super) pending: Option<Pending>,
}

/// Merges `patch` into the connection `id` of `doc` (E-1.10), `disk` being
/// the file on disk as `GET /admin/config` shows it. Where it is in the
/// list of connections.
///
/// # Errors
///
/// 404 `endpoint_not_found`; 400 `malformed_request` for another `id`
/// or an address S-16.24 refuses from a route, pointing into the patch.
pub(super) fn change(
    doc: &mut Map<String, Value>,
    id: &str,
    patch: &Map<String, Value>,
    disk: &Map<String, Value>,
) -> Result<usize, ApiError> {
    let at = doc
        .get("endpoint")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .position(|item| item.get("id").and_then(Value::as_str) == Some(id))
        })
        .ok_or_else(|| not_found(id))?;
    match patch.get("id") {
        None => {}
        Some(Value::String(given)) if given == id => {}
        Some(other) => {
            return Err(malformed(
                &pointer(&["id"]),
                format!(
                    "the patch names {other}, not `{id}` as the path does: an endpoint's id cannot be changed; connect a new one and disconnect this one"
                ),
            ));
        }
    }
    let mut patch = patch.clone();
    if let Some(Value::String(address)) = patch.get_mut("base_url") {
        *address = address.trim().to_owned();
        check_address(id, address, disk, &pointer(&["base_url"]))?;
    }
    if let Some(entry) = doc
        .get_mut("endpoint")
        .and_then(Value::as_array_mut)
        .and_then(|items| items.get_mut(at))
    {
        merge_patch(entry, &Value::Object(patch));
        if let Some(entry) = entry.as_object_mut() {
            entry.insert("id".to_owned(), json!(id));
        }
    }
    Ok(at)
}

/// How the connection `id`, as it will be (`staged`), differs from what
/// runs (`running`, none when it does not), given the rows `rows` from
/// what runs to the settings as they will be: added when it does not
/// run; changed when a row is about one of its keys or the models it
/// serves differ.
pub(super) fn pending_of(
    id: &str,
    staged: &Detail,
    running: Option<&Detail>,
    rows: &[Change],
) -> Option<Pending> {
    let Some(running) = running else {
        return Some(Pending::Added);
    };
    let about = rows.iter().any(|row| {
        row.segments.len() > 2
            && row
                .segments
                .first()
                .is_some_and(|piece| piece == "endpoint")
            && row.segments.get(1).is_some_and(|piece| piece == id)
    });
    (about || staged.view.models != running.view.models).then_some(Pending::Changed)
}

/// The headers of the connection `id` in `doc` (as `GET /admin/config`
/// shows them: each value `"***"`); none when it has none.
pub(super) fn headers(doc: &Map<String, Value>, id: &str) -> Map<String, Value> {
    doc.get("endpoint")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .find(|entry| text(entry, "id") == Some(id))
        .and_then(|entry| entry.get("headers"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The connection `id` of the settings `doc` (as `GET /admin/config`
/// shows them), its key `key`.
pub(super) fn detail(doc: &Map<String, Value>, id: &str, key: (Status, Option<String>)) -> Detail {
    Detail {
        view: super::views::staged_view(doc, id, key),
        headers: headers(doc, id),
    }
}

#[cfg(test)]
#[path = "change-tests.rs"]
mod tests;
