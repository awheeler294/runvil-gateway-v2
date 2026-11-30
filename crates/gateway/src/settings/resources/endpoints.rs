//! The endpoint routes' changes (S-16.25 to S-16.28, S-16.32): connecting
//! a provider or adding models to a connection, and disconnecting one,
//! each made on the settings as a resource route sees them (E-1.6,
//! [`super::current`]) and then staged as every staging write is. The
//! routes themselves are [`routes`]; how a key will read once applied is
//! [`keys`]. Reading one connection and changing some of its keys
//! (E-1.10) are `one` and `change`.
//!
//! - A new model is always named `<id>/<upstream>` (S-16.27; decision 443,
//!   provisional); a model item naming its own `name` or `endpoints` is
//!   refused.
//! - The address is the body's, else the connection's own, else the
//!   built-in list's (S-16.27 step 2, with the owner's change of decision
//!   449, which replaced decision 444). An entry with no address of its
//!   own takes the list's, as before.
//! - A model's missing keys come from the sheet's provider named as the
//!   connection, its model whose `id` is the upstream name (decision 445);
//!   with no sheet yet, only the defaults.

mod change;
pub(crate) mod keys;
mod models;
mod one;
mod remove;
pub(crate) mod routes;
mod views;

pub(crate) use remove::{Removed, disconnect};
use serde_json::{Map, Value, json};

use crate::download::sheet::types::Sheet;
use crate::http::error::{ApiError, ErrorItem};
use crate::settings::online::{address, is_nearby};
use crate::settings::view::secrets::{STARS, Status};

/// The built-in list of providers (S-16.25): `id`, `protocol`, `base_url`.
/// Google Gemini connects in its own format at its own address (the
/// owner's decision 627); one saved the OpenAI way keeps its own address
/// and format (decision 449).
pub(crate) const BUILT_IN: [(&str, &str, &str); 15] = [
    ("openai", "openai", "https://api.openai.com/v1"),
    ("anthropic", "anthropic", "https://api.anthropic.com/v1"),
    (
        "gemini",
        "gemini",
        "https://generativelanguage.googleapis.com/v1beta",
    ),
    ("openrouter", "openai", "https://openrouter.ai/api/v1"),
    ("groq", "openai", "https://api.groq.com/openai/v1"),
    ("deepseek", "openai", "https://api.deepseek.com/v1"),
    ("mistral", "openai", "https://api.mistral.ai/v1"),
    ("xai", "openai", "https://api.x.ai/v1"),
    ("moonshot", "openai", "https://api.moonshot.ai/v1"),
    (
        "qwen",
        "openai",
        "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
    ),
    ("nvidia", "openai", "https://integrate.api.nvidia.com/v1"),
    ("minimax", "openai", "https://api.minimax.io/v1"),
    ("stepfun", "openai", "https://api.stepfun.com/v1"),
    ("meta", "openai", "https://api.llama.com/compat/v1"),
    ("cohere", "openai", "https://api.cohere.ai/compatibility/v1"),
];

/// The keys a model item may not give: the route sets them (decision 443).
const SET_BY_THE_ROUTE: [&str; 2] = ["name", "endpoints"];

/// One item of `models` (S-16.27): the provider's name for the model, and
/// the `[[model]]` keys it gives.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ModelItem {
    /// `upstream`.
    pub(crate) upstream: String,
    /// The other keys given (none for a plain name).
    pub(crate) keys: Map<String, Value>,
}

/// `POST /admin/endpoints/{id}`'s body (S-16.27).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Connect {
    /// `api_key`, spaces around it removed; `None` when absent or empty.
    pub(crate) api_key: Option<String>,
    /// `base_url`, as sent.
    pub(crate) base_url: Option<String>,
    /// `models`.
    pub(crate) models: Vec<ModelItem>,
}

/// The JSON Pointer (RFC 6901) to `parts` in the body (E-1.5).
pub(crate) fn pointer(parts: &[&str]) -> String {
    parts.iter().fold(String::new(), |mut at, part| {
        at.push('/');
        at.push_str(part);
        at
    })
}

/// A 400 `malformed_request` about the body at `pointer`.
fn malformed(pointer: &str, message: impl Into<String>) -> ApiError {
    let message = message.into();
    ApiError::malformed(message.clone()).with_errors(vec![ErrorItem::new(
        pointer.to_owned(),
        message,
        None,
    )])
}

/// A 422 `config_write_rejected` about the body at `pointer`.
fn rejected(pointer: &str, message: String) -> ApiError {
    ApiError::new(
        axum::http::StatusCode::UNPROCESSABLE_ENTITY,
        crate::http::error::ErrorType::InvalidRequest,
        "config_write_rejected",
        message.clone(),
    )
    .with_errors(vec![ErrorItem::new(pointer.to_owned(), message, None)])
}

/// Whether `id` is letters, digits, `-` and `_` (S-16.27 step 1).
///
/// # Errors
///
/// 400 `malformed_request` when it is not.
pub(crate) fn check_id(id: &str) -> Result<(), ApiError> {
    let fine = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if fine {
        Ok(())
    } else {
        Err(malformed("", "endpoint ids are letters, digits, - and _"))
    }
}

/// `sent` read as [`Connect`].
///
/// # Errors
///
/// 400 `malformed_request` for a body of the wrong shape, pointing at the
/// field.
pub(crate) fn connect_body(sent: &Map<String, Value>) -> Result<Connect, ApiError> {
    let mut body = Connect::default();
    for (key, value) in sent {
        let at = pointer(&[key]);
        match (key.as_str(), value) {
            ("api_key" | "base_url", Value::Null) => {}
            ("api_key", Value::String(text)) => {
                // `"***"` is no new key: it keeps the current one, if any (decision 448).
                body.api_key =
                    Some(text.trim().to_owned()).filter(|key| !key.is_empty() && key != STARS);
            }
            ("base_url", Value::String(text)) => body.base_url = Some(text.clone()),
            ("api_key" | "base_url", _) => {
                return Err(malformed(&at, format!("{key} must be text")));
            }
            ("models", Value::Array(items)) => {
                for (index, item) in items.iter().enumerate() {
                    body.models
                        .push(model_item(item, &pointer(&["models", &index.to_string()]))?);
                }
            }
            ("models", _) => return Err(malformed(&at, "models must be a list")),
            _ => {
                return Err(malformed(
                    &at,
                    format!("unknown field `{key}`: the body takes api_key, base_url and models"),
                ));
            }
        }
    }
    Ok(body)
}

/// One item of `models`, at `at` in the body.
fn model_item(item: &Value, at: &str) -> Result<ModelItem, ApiError> {
    let upstream = |text: &str, at: &str| {
        let text = text.trim();
        if text.is_empty() {
            Err(malformed(at, "a model's upstream name must not be empty"))
        } else {
            Ok(text.to_owned())
        }
    };
    match item {
        Value::String(text) => Ok(ModelItem {
            upstream: upstream(text, at)?,
            keys: Map::new(),
        }),
        Value::Object(keys) => {
            let Some(Value::String(text)) = keys.get("upstream") else {
                return Err(malformed(
                    &format!("{at}/upstream"),
                    "a model given as an object needs upstream, as text",
                ));
            };
            let upstream = upstream(text, &format!("{at}/upstream"))?;
            if let Some(key) = SET_BY_THE_ROUTE.iter().find(|key| keys.contains_key(**key)) {
                return Err(malformed(
                    &format!("{at}/{key}"),
                    format!(
                        "a model's {key} is set by the route: the model is named <id>/<upstream> and served by this connection"
                    ),
                ));
            }
            let mut keys = keys.clone();
            keys.remove("upstream");
            Ok(ModelItem { upstream, keys })
        }
        _ => Err(malformed(
            at,
            "a model is its upstream name (text) or an object with upstream",
        )),
    }
}

/// The current key of a connection, as it will read once applied
/// ([`keys`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyNow {
    /// A key that can be read.
    Set,
    /// None.
    Missing,
    /// A saved key that cannot be read (S-2.14).
    Reenter,
}

impl From<Status> for KeyNow {
    fn from(status: Status) -> Self {
        match status {
            Status::Set => Self::Set,
            Status::Missing => Self::Missing,
            Status::Reenter => Self::Reenter,
        }
    }
}

/// What a connect changed, for its answer and its refusals' pointers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Connected {
    /// The connection's place in `endpoint`.
    pub(crate) endpoint: usize,
    /// Each new model's place in `model`, with its place in the body's
    /// `models`.
    pub(crate) models: Vec<(usize, usize)>,
}

/// A connection's address without a trailing `/` (S-16.1).
fn bare(address: &str) -> &str {
    address.trim().trim_end_matches('/')
}

/// The text of `key` in `object`.
fn text<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str)
}

/// The entries of the list `name`, taken out of `doc` (none when it has
/// no such list); [`put`] puts them back.
fn take(doc: &mut Map<String, Value>, name: &str) -> Vec<Value> {
    match doc.remove(name) {
        Some(Value::Array(items)) => items,
        Some(other) => {
            // Not a list: left as it was, for the checks to refuse.
            doc.insert(name.to_owned(), other);
            Vec::new()
        }
        None => Vec::new(),
    }
}

/// Puts `items` back as the list `name` of `doc`; an empty list is left
/// out, as a file without the section has it.
fn put(doc: &mut Map<String, Value>, name: &str, items: Vec<Value>) {
    if !items.is_empty() {
        doc.insert(name.to_owned(), Value::Array(items));
    }
}

/// What a connect is given beside the body: the connection's `id`, the
/// file on disk as `GET /admin/config` shows it (for S-16.24's route
/// rule), the current key's state, and the sheet in use.
pub(crate) struct Given<'a> {
    /// The connection's `id`.
    pub(crate) id: &'a str,
    /// `gateway.toml` on disk, as `GET /admin/config` shows it.
    pub(crate) disk: &'a Map<String, Value>,
    /// The connection's current key, staged or applied.
    pub(crate) key: KeyNow,
    /// The cloud model sheet in use, when there is one.
    pub(crate) sheet: Option<&'a Sheet>,
    /// Whether the caller may send keys: false for a named key whose
    /// scope is below `admin` (E-3.5), which connects with no key instead.
    pub(crate) keys_allowed: bool,
}

/// The address and protocol of a connect (S-16.27 step 2): `sent`, with
/// the built-in list's protocol for a listed `id`, else `openai`; else the
/// connection's `current` one (the owner's answer to SPEC-QUESTIONS.md row
/// 40, decision 449); else the list's entry;
/// checked as S-16.24 says for a route, `disk` being the file on disk.
fn address_for(
    id: &str,
    sent: Option<&str>,
    current: Option<&(String, String)>,
    disk: &Map<String, Value>,
) -> Result<(String, String), ApiError> {
    let listed = BUILT_IN.iter().find(|(name, _, _)| *name == id);
    let (base_url, protocol, at) = if let Some(sent) = sent {
        let protocol = listed.map_or("openai", |(_, protocol, _)| *protocol);
        (
            sent.trim().to_owned(),
            protocol.to_owned(),
            pointer(&["base_url"]),
        )
    } else if let Some((address, protocol)) = current.filter(|(address, _)| !address.is_empty()) {
        (address.clone(), protocol.clone(), String::new())
    } else if let Some((_, protocol, address)) = listed {
        ((*address).to_owned(), (*protocol).to_owned(), String::new())
    } else {
        return Err(malformed(
            "",
            format!("`{id}` is not a known provider: send its base_url"),
        ));
    };
    check_address(id, &base_url, disk, &at)?;
    Ok((base_url, protocol))
}

/// S-16.24's check of the address `base_url` sent to a route for the
/// connection `id`, `disk` being the file on disk (an address on this
/// computer or the home network passes only as that connection's address
/// already there).
///
/// # Errors
///
/// 400 `malformed_request` with S-16.24's reason, pointing at `at`.
pub(crate) fn check_address(
    id: &str,
    base_url: &str,
    disk: &Map<String, Value>,
    at: &str,
) -> Result<(), ApiError> {
    let in_file = disk
        .get("endpoint")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .any(|entry| {
            text(entry, "id") == Some(id)
                && text(entry, "base_url").map(bare) == Some(bare(base_url))
        });
    let checked = address(base_url).and_then(|()| {
        if is_nearby(base_url) && !in_file {
            Err("is on this computer or the home network: such an address can only be written in gateway.toml by hand")
        } else {
            Ok(())
        }
    });
    checked.map_err(|reason| {
        malformed(
            at,
            format!("endpoint \"{id}\".base_url: {base_url} {reason}"),
        )
    })
}

/// S-16.27 step 3: a new key (`given`), else a current key to keep
/// (`kept`: an existing connection whose address stays) that can be read.
fn key_check(id: &str, given: bool, kept: bool, moved: bool, key: KeyNow) -> Result<(), ApiError> {
    if given {
        return Ok(());
    }
    let message = if moved {
        format!("changing the address of `{id}` clears its saved API key: enter the key again")
    } else if kept && key == KeyNow::Reenter {
        format!("the saved API key for `{id}` can't be read and must be entered again")
    } else if kept && key == KeyNow::Set {
        return Ok(());
    } else {
        "an API key is needed to connect this provider".to_owned()
    };
    Err(malformed(&pointer(&["api_key"]), message))
}

/// Makes `body`'s connect in `doc` (S-16.27, S-16.32).
///
/// # Errors
///
/// S-16.27's refusals, each pointing into the body (E-1.5).
pub(crate) fn connect(
    doc: &mut Map<String, Value>,
    body: Connect,
    given: &Given<'_>,
) -> Result<Connected, ApiError> {
    let id = given.id;
    check_id(id)?;
    let existing = doc
        .get("endpoint")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .position(|item| item.get("id").and_then(Value::as_str) == Some(id))
        });
    let current = existing.and_then(|at| {
        let entry = doc.get("endpoint")?.as_array()?.get(at)?.as_object()?;
        let base_url = text(entry, "base_url").unwrap_or_default().to_owned();
        let protocol = text(entry, "protocol").unwrap_or("openai").to_owned();
        Some((base_url, protocol))
    });
    let (base_url, protocol) =
        address_for(id, body.base_url.as_deref(), current.as_ref(), given.disk)?;
    let moved = current
        .as_ref()
        .is_some_and(|(address, _)| bare(address) != bare(&base_url));
    if given.keys_allowed {
        key_check(
            id,
            body.api_key.is_some(),
            current.is_some() && !moved,
            moved,
            given.key,
        )?;
    } else if body
        .api_key
        .as_deref()
        .is_some_and(crate::settings::stage::keys_sent::is_new_key)
    {
        // E-3.5: no new key from this caller; without one the connection
        // is staged with its key missing (or kept), never refused for it.
        let message = crate::http::error::KEYS_NOT_ALLOWED.to_owned();
        let hint = Some(crate::settings::stage::keys_sent::HINT);
        let item = ErrorItem::new(pointer(&["api_key"]), message, hint);
        return Err(crate::http::error::ApiError::keys_not_allowed().with_errors(vec![item]));
    }
    let mut endpoints = take(doc, "endpoint");
    let place = existing.unwrap_or_else(|| {
        endpoints.push(json!({"id": id}));
        endpoints.len() - 1
    });
    if let Some(Value::Object(entry)) = endpoints.get_mut(place) {
        if existing.is_none() || moved {
            entry.insert("base_url".to_owned(), Value::String(base_url));
            if protocol != "openai" || entry.contains_key("protocol") {
                entry.insert("protocol".to_owned(), Value::String(protocol));
            }
        }
        if let Some(key) = &body.api_key {
            entry.insert("api_key".to_owned(), Value::String(key.clone()));
        }
    }
    put(doc, "endpoint", endpoints);
    let provider = given.sheet.and_then(|sheet| sheet.providers.get(id));
    let mut models = take(doc, "model");
    let mut added = Vec::new();
    for (index, item) in body.models.into_iter().enumerate() {
        let name = format!("{id}/{}", item.upstream);
        let present = models.iter().filter_map(Value::as_object).any(|model| {
            text(model, "name") == Some(name.as_str())
                && model
                    .get("endpoints")
                    .and_then(Value::as_array)
                    .is_some_and(|list| list.iter().any(|named| named.as_str() == Some(id)))
        });
        if present {
            continue;
        }
        let entry = provider.and_then(|provider| {
            provider
                .models
                .iter()
                .find(|model| model.id == item.upstream)
        });
        let filled = models::filled(&name, &item, entry, id)
            .map_err(|message| rejected(&pointer(&["models", &index.to_string()]), message))?;
        models.push(Value::Object(filled));
        added.push((models.len() - 1, index));
    }
    put(doc, "model", models);
    Ok(Connected {
        endpoint: place,
        models: added,
    })
}

#[cfg(test)]
#[path = "endpoints-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "endpoints/stage_key-tests.rs"]
mod stage_key_tests;
