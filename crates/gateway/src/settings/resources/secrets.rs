//! Write-only secrets (E-1.14): `GET /admin/secrets` lists every secret
//! setting's state, never its value (S-2.12), and `PUT` and `DELETE
//! /admin/secrets/{name}` set or clear one, staged like any setting
//! (S-2.7) on the same change as `/admin/hf/token` and the endpoint
//! routes, keys held encrypted once applied (S-2.13). The routes are
//! [`routes`]; the answers' shapes [`answers`]; the list [`list`].
//!
//! - The secrets are `server.api_key` (shown, never changed here: S-2.11),
//!   `endpoint.<id>.api_key` for each connection, `tools.web_search.api_key`
//!   and `hf.token` (decision 468).
//! - Each shows `status` and `hint` as they will be once the staged edit
//!   is applied (S-2.2's order: the file's value, `${NAME}` resolved, then
//!   `HF_TOKEN` for the token, then the saved key), `variable` (the name a
//!   lone `${NAME}` in the file gives, else null), `used_by` (a
//!   connection's models, those whose first connection it is, of every
//!   kind; `["server"]`, `["web_search"]`, `["hf"]` for the others),
//!   `changeable` and `pending` (E-1.6). A connection the staged edit
//!   removes is still listed, `removed` and not changeable.
//! - A `PUT` takes `{"value"}` (exactly as typed, a line break anywhere
//!   refused; `"***"` keeps the key; the token as S-17.8 trims it) or
//!   `{"variable"}`, which writes `${NAME}`: refused
//!   as every new reference is, unless the settings already hold that
//!   same reference there (decisions 406, 477, 485). Typed text is saved
//!   exactly as typed, `$$` included (decision 486).

use std::path::Path;

use axum::http::StatusCode;
use serde_json::{Map, Value};
use toml::{Table, Value as Toml};

use super::endpoints::pointer;
use super::set_at;
use crate::http::error::{ApiError, ErrorItem, ErrorType};
use crate::settings::stage::files;
use crate::settings::store::{HF_TOKEN, OWN_KEY, Saved, Status as Stored, Store};
use crate::settings::view::secrets::{Status, hint, is_reference};

pub(crate) mod answers;
mod list;
mod routes;

pub(crate) use answers::SecretView;
pub(crate) use list::{Sides, listed};

/// The web search's key (S-23.8).
const SEARCH_KEY: &str = "tools.web_search.api_key";

/// The longest Hugging Face token, in characters, once trimmed (S-17.8).
const MAX_TOKEN_CHARS: usize = 512;

/// One secret setting (E-1.14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Name {
    /// `server.api_key`, the Gateway's own key: shown, never changed here.
    Own,
    /// `endpoint.<id>.api_key`.
    Endpoint(String),
    /// `tools.web_search.api_key`.
    WebSearch,
    /// `hf.token`.
    HfToken,
}

impl Name {
    /// The secret's name.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Own => OWN_KEY.to_owned(),
            Self::Endpoint(id) => format!("endpoint.{id}.api_key"),
            Self::WebSearch => SEARCH_KEY.to_owned(),
            Self::HfToken => HF_TOKEN.to_owned(),
        }
    }
}

/// The secret named `text`.
///
/// # Errors
///
/// 404 `secret_not_found` for any other name (E-1.14).
pub(crate) fn name_of(text: &str) -> Result<Name, ApiError> {
    let id = text
        .strip_prefix("endpoint.")
        .and_then(|rest| rest.strip_suffix(".api_key"));
    match (text, id) {
        (OWN_KEY, _) => Ok(Name::Own),
        (SEARCH_KEY, _) => Ok(Name::WebSearch),
        (HF_TOKEN, _) => Ok(Name::HfToken),
        // Any id S-16.1 allows: text that is not empty, dots included.
        (_, Some(id)) if !id.is_empty() => Ok(Name::Endpoint(id.to_owned())),
        _ => Err(not_found(text)),
    }
}

/// The 404 for the secret `text` (E-1.14).
pub(crate) fn not_found(text: &str) -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        ErrorType::InvalidRequest,
        "secret_not_found",
        format!(
            "there is no secret {text:?}: the secrets are server.api_key, endpoint.<id>.api_key \
             for each connection, tools.web_search.api_key and hf.token"
        ),
    )
    .structured()
}

/// S-2.11's refusal of a change to the Gateway's own key.
pub(crate) fn own_rejected() -> ApiError {
    let message = format!("these settings can only be changed by editing gateway.toml: {OWN_KEY}");
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorType::InvalidRequest,
        "config_write_rejected",
        message,
    )
    .structured()
}

/// Whether the settings `doc` have a `[tools.web_search]` table: the only
/// place the web search's key has (S-2.6 shows a saved one only there, so
/// a key staged without it would be dropped by the next write).
pub(crate) fn search_placed(doc: &Map<String, Value>) -> bool {
    super::at(doc, &["tools", "web_search"]).is_some_and(Value::is_object)
}

/// The refusal of a web search key with no `[tools.web_search]` table,
/// pointing at `field` in the body (E-1.5).
pub(crate) fn search_unplaced(field: &str) -> ApiError {
    let message = format!(
        "{SEARCH_KEY}: gateway.toml has no [tools.web_search] section, which the key needs: \
         set up the web search first"
    );
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorType::InvalidRequest,
        "config_write_rejected",
        message.clone(),
    )
    .with_errors(vec![ErrorItem::new(field.to_owned(), message, None)])
}

/// What a `PUT` sends (E-1.14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sent {
    /// Key text as typed: a new key, or `"***"` to keep the current one.
    Value(String),
    /// The name of an environment variable, written as `${NAME}`.
    Variable(String),
}

impl Sent {
    /// The text written at the secret's place.
    pub(crate) fn written(&self) -> String {
        match self {
            Self::Value(text) => text.clone(),
            Self::Variable(name) => format!("${{{name}}}"),
        }
    }

    /// The body's field it came from (E-1.5).
    pub(crate) const fn field(&self) -> &'static str {
        match self {
            Self::Value(_) => "value",
            Self::Variable(_) => "variable",
        }
    }
}

/// `PUT /admin/secrets/{name}`'s body read for the secret `name`.
///
/// # Errors
///
/// 400 `malformed_request` (E-1.14): not a JSON object, a field other
/// than `value` and `variable`, both or neither, a field that is not
/// text, a value empty or holding a line break once trimmed, a token
/// beyond S-17.8's limits, a variable that is no name. The text sent is
/// never part of a message.
pub(crate) fn sent_of(bytes: &[u8], name: &Name) -> Result<Sent, ApiError> {
    let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(bytes) else {
        return Err(bad(
            &[],
            "the body must be a JSON object with value or variable",
        ));
    };
    if let Some(other) = object
        .keys()
        .find(|key| !matches!(key.as_str(), "value" | "variable"))
    {
        return Err(bad(
            &[other],
            &format!("unknown field `{other}`: the body takes value or variable"),
        ));
    }
    match (object.get("value"), object.get("variable")) {
        (Some(value), None) => value_of(value, name).map(Sent::Value),
        (None, Some(variable)) => variable_of(variable).map(Sent::Variable),
        _ => Err(bad(&[], "send either value (a key) or variable (its name)")),
    }
}

/// 400 `malformed_request` with `message`, about `at` in the body.
fn bad(at: &[&str], message: &str) -> ApiError {
    ApiError::malformed(message).with_errors(vec![ErrorItem::new(
        pointer(at),
        message.to_owned(),
        None,
    )])
}

/// A `PUT`'s `value` for the secret `name`: exactly as typed (decision
/// 486), except the token, trimmed as S-17.8 says (surrounding spaces,
/// then quotes, then spaces). A line break anywhere is refused (E-1.14),
/// and so is text of spaces only, which no key is.
fn value_of(value: &Value, name: &Name) -> Result<String, ApiError> {
    let Value::String(text) = value else {
        return Err(bad(&["value"], "value must be text"));
    };
    if text.contains(['\n', '\r']) {
        return Err(bad(
            &["value"],
            "value must be one line: it holds a line break",
        ));
    }
    if *name == Name::HfToken {
        let token = text.trim().trim_matches(['"', '\'']).trim();
        let count = token.chars().count();
        if count == 0 || count > MAX_TOKEN_CHARS {
            return Err(bad(
                &["value"],
                "the token must be 1 to 512 characters once surrounding spaces and quotes are removed",
            ));
        }
        return Ok(token.to_owned());
    }
    if text.trim().is_empty() {
        return Err(bad(&["value"], "value must not be empty"));
    }
    Ok(text.clone())
}

/// A `PUT`'s `variable`: a name a `${NAME}` reference can hold.
fn variable_of(variable: &Value) -> Result<String, ApiError> {
    let Value::String(text) = variable else {
        return Err(bad(&["variable"], "variable must be text"));
    };
    let name = text.trim();
    if name.contains(['\n', '\r']) || !is_reference(&format!("${{{name}}}")) {
        return Err(bad(
            &["variable"],
            "variable must be the name of an environment variable",
        ));
    }
    Ok(name.to_owned())
}

/// A secret's state (S-2.12): its `status`, `hint` and the variable a
/// lone `${NAME}` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct State {
    /// Set, missing or reenter.
    pub(crate) status: Status,
    /// The hint, never the value.
    pub(crate) hint: Option<String>,
    /// The variable a lone `${NAME}` in the file names.
    pub(crate) variable: Option<String>,
}

/// The state of the secret `name` in the settings file `table` with the
/// saved keys `saved` (S-2.2's order; the environment through `var`): a
/// blank or unresolved value in the file falls through, as a request
/// finds it (decision 448). The Gateway's own key falls back to nothing
/// here: [`listed`] gives it.
pub(crate) fn state_in(
    table: &Table,
    saved: &Saved,
    name: &Name,
    var: &dyn Fn(&str) -> Option<String>,
) -> State {
    let written = written_at(table, name);
    let variable = written
        .filter(|text| is_reference(text))
        .and_then(|text| text.strip_prefix("${"))
        .and_then(|text| text.strip_suffix('}'))
        .map(str::to_owned);
    let resolved = written
        .and_then(|text| crate::settings::expand::resolve(text, var).ok())
        .filter(|text| !text.trim().is_empty());
    let from_variable = (*name == Name::HfToken)
        .then(|| var("HF_TOKEN"))
        .flatten()
        .filter(|text| !text.trim().is_empty());
    let (status, hint) = match resolved.or(from_variable) {
        Some(value) => (Status::Set, hint(Some(value.trim()))),
        None => saved_state(saved, &name.text()),
    };
    State {
        status,
        hint,
        variable,
    }
}

/// `doc` (the settings as `GET /admin/config` shows them) with the secret
/// `name` set to `value`, or removed for `None`: where it is in a
/// document `PUT /admin/config` takes (its problems' pointer there).
///
/// # Errors
///
/// 404 `secret_not_found` for a connection `doc` does not have; 422
/// `config_write_rejected` for the Gateway's own key (S-2.11).
pub(crate) fn put_in(
    doc: &mut Map<String, Value>,
    name: &Name,
    value: Option<String>,
) -> Result<String, ApiError> {
    let value = value.map(Value::String);
    match name {
        Name::Own => Err(own_rejected()),
        Name::HfToken => {
            set_at(doc, &["hf", "token"], value);
            Ok(pointer(&["config", "hf", "token"]))
        }
        Name::WebSearch => {
            set_at(doc, &["tools", "web_search", "api_key"], value);
            Ok(pointer(&["config", "tools", "web_search", "api_key"]))
        }
        Name::Endpoint(id) => {
            let entries = doc.get_mut("endpoint").and_then(Value::as_array_mut);
            let found = entries
                .into_iter()
                .flatten()
                .enumerate()
                .find_map(|(index, item)| {
                    let entry = item.as_object_mut()?;
                    (entry.get("id").and_then(Value::as_str) == Some(id.as_str()))
                        .then_some((index, entry))
                });
            let Some((index, entry)) = found else {
                return Err(not_found(&name.text()));
            };
            match value {
                Some(value) => {
                    entry.insert("api_key".to_owned(), value);
                }
                None => {
                    entry.remove("api_key");
                }
            }
            Ok(pointer(&[
                "config",
                "endpoint",
                &index.to_string(),
                "api_key",
            ]))
        }
    }
}

/// The settings file and its keys as they will be once the staged edit
/// is applied: the staged file with the staged keys, else the file on
/// disk with the saved keys.
///
/// # Errors
///
/// Why, when a file cannot be read.
pub(crate) fn will_be(settings_file: &Path, store: &Store) -> Result<(Table, Saved), String> {
    let (text, saved) = match files::staged_edit(settings_file, store)? {
        Some((text, Some(_))) => (text, store.read_next()),
        Some((text, None)) => (text, store.read()),
        None => {
            let text = std::fs::read_to_string(settings_file)
                .map_err(|error| format!("{} cannot be read: {error}", settings_file.display()))?;
            (text, store.read())
        }
    };
    let table: Table = text
        .parse()
        .map_err(|_| format!("{} is not valid TOML", settings_file.display()))?;
    Ok((table, saved))
}

/// The text the settings file `table` holds for the secret `name`.
fn written_at<'a>(table: &'a Table, name: &Name) -> Option<&'a str> {
    match name {
        Name::Own => text_at(table, &["server", "api_key"]),
        Name::WebSearch => text_at(table, &["tools", "web_search", "api_key"]),
        Name::HfToken => text_at(table, &["hf", "token"]),
        Name::Endpoint(id) => endpoints(table)
            .into_iter()
            .find(|entry| entry.get("id").and_then(Toml::as_str) == Some(id.as_str()))
            .and_then(|entry| entry.get("api_key"))
            .and_then(Toml::as_str),
    }
}

/// The value written at `path` in `table`, as text.
fn text_at<'a>(table: &'a Table, path: &[&str]) -> Option<&'a str> {
    let (last, parents) = path.split_last()?;
    let mut inner = table;
    for part in parents {
        inner = inner.get(*part)?.as_table()?;
    }
    inner.get(*last).and_then(Toml::as_str)
}

/// The `[[endpoint]]` entries of `table`.
fn endpoints(table: &Table) -> Vec<&Table> {
    table
        .get("endpoint")
        .and_then(Toml::as_array)
        .into_iter()
        .flatten()
        .filter_map(Toml::as_table)
        .collect()
}

/// The saved key's state (S-2.14).
fn saved_state(saved: &Saved, setting: &str) -> (Status, Option<String>) {
    match saved.status(setting) {
        Some(Stored::Set(key)) => (Status::Set, hint(Some(key.as_str()))),
        Some(Stored::Reenter(_)) => (Status::Reenter, None),
        None => (Status::Missing, None),
    }
}

#[cfg(test)]
#[path = "secrets-tests.rs"]
mod tests;
