//! S-23.9's failures, every message starting `web_search: ` and never
//! holding the key (S-3.15) or the address asked.
//!
//! The provider's own error answer ([`provider_error`]) keeps its status,
//! with S-4.18's type and code. Its message is S-4.18's: the body's
//! `error.message` when the body is JSON with one ([`provider_message`]),
//! else the body's text, else (an empty body) `the search provider
//! answered <status>`; every copy of the key in it becomes `<redacted>`
//! ([`hidden`]), then line breaks become spaces and the whole message, `web_search: `
//! included, is cut at 4,096 characters.

use std::fmt::Write as _;

use axum::http::StatusCode;
use serde_json::Value;

use crate::chat::upstream::{own_error, read_bounded};
use crate::http::error::{ApiError, ErrorType};
use crate::startup::causes;

/// The most of the provider's error answer that is read, in bytes: plenty
/// for the 4,096 characters kept.
const ERROR_BODY_LIMIT: usize = 64 * 1024;

/// What a copy of the key in a message becomes (S-3.15).
const HIDDEN: &str = "<redacted>";

/// The shortest start of the key hidden when the text ends with it.
const SHORTEST_TAIL: usize = 4;

/// The provider's own error answer `reply` to a request sent with `key`
/// (S-4.18), or the 502 when its body breaks off.
pub(super) async fn provider_error(reply: reqwest::Response, key: &str) -> ApiError {
    let status = reply.status();
    match read_bounded(reply, ERROR_BODY_LIMIT).await {
        Ok(body) => own_answer(status, &body, key),
        Err(error) => broke_off(error),
    }
}

/// The provider's own error answer `status` with `body`, sent with `key`.
pub(super) fn own_answer(status: StatusCode, body: &[u8], key: &str) -> ApiError {
    let said = provider_message(body).unwrap_or_else(|| String::from_utf8_lossy(body).into_owned());
    let said = if said.trim().is_empty() {
        format!("the search provider answered {}", status.as_u16())
    } else {
        said
    };
    let said = hidden(said, key);
    // Not JSON, so `own_error` takes it as text: line breaks become spaces
    // and it is cut at 4,096 characters, the type and code by status.
    own_error(status, format!("web_search: {said}").as_bytes())
}

/// `text` with every copy of `key` hidden: as written, JSON-escaped (a
/// JSON body without `error.message` is passed on as text) and
/// percent-encoded with upper- or lowercase hex; then, when `text` ends
/// with the start of one of those (at least [`SHORTEST_TAIL`] characters,
/// where the body read was cut), that start too. A copy changed otherwise
/// (base64, another letter case) is not recognized.
fn hidden(text: String, key: &str) -> String {
    if key.is_empty() {
        return text;
    }
    let forms = forms(key);
    let mut text = text;
    for form in &forms {
        text = text.replace(form.as_str(), HIDDEN);
    }
    // The longest start of any form that the text ends with.
    let tail = forms
        .iter()
        .filter_map(|form| {
            (SHORTEST_TAIL..form.len())
                .rev()
                .filter(|end| form.is_char_boundary(*end))
                .find(|end| text.ends_with(&form[..*end]))
        })
        .max();
    if let Some(tail) = tail {
        text.truncate(text.len() - tail);
        text.push_str(HIDDEN);
    }
    text
}

/// The ways `key` may be written in an answer: as it is, JSON-escaped, and
/// percent-encoded with upper- and lowercase hex.
fn forms(key: &str) -> Vec<String> {
    let escaped = serde_json::to_string(key).unwrap_or_default();
    let escaped = escaped
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(key)
        .to_owned();
    let encoded = |lower: bool| {
        key.bytes().fold(String::new(), |mut text, byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                text.push(char::from(byte));
            } else if lower {
                let _ = write!(text, "%{byte:02x}");
            } else {
                let _ = write!(text, "%{byte:02X}");
            }
            text
        })
    };
    let mut forms = vec![key.to_owned()];
    for form in [escaped, encoded(false), encoded(true)] {
        if !forms.contains(&form) {
            forms.push(form);
        }
    }
    forms
}

/// The provider's own message in its error `body`: `error.message` when the
/// body is JSON with one, as S-4.18 names it. A Brave-only field beyond the
/// spec would be read here (the owner's question 2 in PLAN-31.md); none is.
fn provider_message(body: &[u8]) -> Option<String> {
    serde_json::from_slice::<Value>(body)
        .ok()?
        .get("error")?
        .get("message")?
        .as_str()
        .map(str::to_owned)
}

/// The 502 `upstream_transport` for an answer whose body broke off.
pub(super) fn broke_off(error: reqwest::Error) -> ApiError {
    transport(&format!(
        "the search provider's answer broke off: {}",
        causes(&error.without_url())
    ))
}

/// The 502 `upstream_transport` saying `detail`.
pub(super) fn transport(detail: &str) -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        ErrorType::Server,
        "upstream_transport",
        format!("web_search: {detail}"),
    )
}

/// The 502 `upstream_protocol` saying `detail`.
pub(super) fn protocol(detail: &str) -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        ErrorType::Server,
        "upstream_protocol",
        format!("web_search: {detail}"),
    )
}

#[cfg(test)]
#[path = "failure-tests.rs"]
mod tests;
