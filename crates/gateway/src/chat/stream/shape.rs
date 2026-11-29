//! What a relayed reply's route changes in it ([`Shape`]): the error event
//! of an early stream (S-8.2), the events that end a stream well (S-8.7;
//! on `/v1/responses` also its own ending events, and on `/v1/messages`
//! `message_stop`, the conductor's rulings), the error events in
//! Anthropic's shape on `/v1/messages` (S-4.8),
//! and, for a local model's old-style completions, the `cmpl-` ids and the
//! usage left out of streams (S-4.4).

use axum::body::Bytes;
use serde_json::{Value, json};

use super::super::sse::data;
use crate::http::error::ApiError;

/// The route whose reply is relayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::chat) enum Shape {
    /// Chat completions, and old-style completions passed on as they come
    /// (an online model's, S-16.7).
    Chat,
    /// A local model's old-style completions (S-4.4): `usage` when the
    /// request asked for it with `stream_options.include_usage`.
    Completions {
        /// Whether the stream keeps its usage.
        usage: bool,
    },
    /// OpenAI Responses (S-4.9).
    Responses,
    /// Anthropic Messages (S-4.6): errors as `event: error` (S-4.8).
    Messages,
}

/// The Responses events that end its stream (the conductor's ruling on
/// S-8.7 for 19.12).
const RESPONSES_ENDINGS: [&str; 3] = [
    "response.completed",
    "response.incomplete",
    "response.failed",
];

/// The Anthropic event that ends its stream (the conductor's ruling for
/// 19.13).
const MESSAGES_ENDING: &str = "message_stop";

/// An id the model server writes, and the old-style id it becomes (S-4.4).
const CHAT_IDS: [&[u8]; 2] = [b"\"id\":\"chatcmpl-", b"\"id\": \"chatcmpl-"];
const OLD_ID: &[u8] = b"\"id\":\"cmpl-";

impl Shape {
    /// An early stream's one error event for `error` (S-8.2), each piece
    /// with its blank line.
    pub(in crate::chat) fn early_error(self, error: &ApiError) -> Vec<Bytes> {
        let object = error.object();
        match self {
            Self::Chat | Self::Completions { .. } => {
                let event = json!({"error": object});
                vec![
                    Bytes::from(format!("data: {event}\n\n")),
                    Bytes::from_static(b"data: [DONE]\n\n"),
                ]
            }
            Self::Messages => vec![super::super::messages::early_event(error)],
            Self::Responses => {
                let code = match object.get("code") {
                    Some(code) if !code.is_null() => code.clone(),
                    _ => object.get("type").cloned().unwrap_or(Value::Null),
                };
                let message = object.get("message").cloned().unwrap_or(Value::Null);
                let event = json!({
                    "type": "response.failed",
                    "response": {"status": "failed", "error": {"code": code, "message": message}},
                });
                vec![Bytes::from(format!(
                    "event: response.failed\ndata: {event}\n\n"
                ))]
            }
        }
    }

    /// Whether `event` ends the stream well, as `data: [DONE]` does.
    pub(in crate::chat) fn ends(self, event: &[u8]) -> bool {
        let endings: &[&str] = match self {
            Self::Responses => &RESPONSES_ENDINGS,
            Self::Messages => &[MESSAGES_ENDING],
            Self::Chat | Self::Completions { .. } => return false,
        };
        let text = String::from_utf8_lossy(event);
        let named = text.lines().find_map(|line| line.strip_prefix("event:"));
        if named.is_some_and(|name| endings.contains(&name.trim())) {
            return true;
        }
        data(event)
            .and_then(|data| serde_json::from_str::<Value>(&data).ok())
            .and_then(|value| value.get("type")?.as_str().map(str::to_owned))
            .is_some_and(|kind| endings.contains(&kind.as_str()))
    }

    /// `event` (its data `data`) as sent on when it is an error event:
    /// in the contract's shape (S-8.8), or on `/v1/messages` Anthropic's
    /// (S-4.8); `None` for any other event.
    pub(in crate::chat) fn error_event(self, event: &[u8], data: &str) -> Option<Vec<u8>> {
        match self {
            Self::Messages => super::super::messages::stream_event(event, data),
            _ => super::errors::error_event(event, data),
        }
    }

    /// The Gateway's own error event with `message` and `code` (S-8.7), in
    /// the route's shape, with its blank line.
    pub(in crate::chat) fn own_error(self, message: &str, code: &str) -> String {
        if self == Self::Messages {
            return super::super::messages::own_event(message);
        }
        let error = json!({"error": {
            "message": message,
            "type": "server_error",
            "code": code,
        }});
        format!(
            "data: {error}

"
        )
    }

    /// `event` as sent on; `None` drops it (S-4.4).
    pub(in crate::chat) fn event(self, event: Vec<u8>) -> Option<Vec<u8>> {
        let Self::Completions { usage } = self else {
            return Some(event);
        };
        let event = if usage { event } else { without_usage(&event)? };
        Some(old_ids(&event))
    }

    /// The shape for a 2xx reply with `status`: old-style completions are
    /// changed only in a 200 reply (S-4.4); any other passes as it came.
    pub(in crate::chat) fn for_status(self, status: u16) -> Self {
        match self {
            Self::Completions { .. } if status != 200 => Self::Chat,
            other => other,
        }
    }

    /// Whether a plain reply's body is changed (so its length is not kept).
    pub(in crate::chat) fn changes_plain(self) -> bool {
        matches!(self, Self::Completions { .. })
    }
}

/// `event` with `usage` removed from each `data:` line holding a JSON
/// object with a `usage` that is not `null`; `None` when such a line's
/// `choices` is an empty list (S-4.4).
fn without_usage(event: &[u8]) -> Option<Vec<u8>> {
    let text = String::from_utf8_lossy(event);
    let mut changed = false;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let (body, end) = match line.strip_suffix("\r\n") {
            Some(body) => (body, "\r\n"),
            None => line
                .strip_suffix('\n')
                .map_or((line, ""), |body| (body, "\n")),
        };
        let Some(value) = body.strip_prefix("data:") else {
            out.push_str(line);
            continue;
        };
        let value = value.strip_prefix(' ').unwrap_or(value);
        match serde_json::from_str::<Value>(value) {
            Ok(Value::Object(mut object))
                if object.get("usage").is_some_and(|usage| !usage.is_null()) =>
            {
                if object
                    .get("choices")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty)
                {
                    return None;
                }
                object.shift_remove("usage");
                out.push_str("data: ");
                out.push_str(&Value::Object(object).to_string());
                out.push_str(end);
                changed = true;
            }
            _ => out.push_str(line),
        }
    }
    Some(if changed {
        out.into_bytes()
    } else {
        event.to_vec()
    })
}

/// `bytes` with every chat id written as an old-style one (S-4.4).
pub(in crate::chat) fn old_ids(bytes: &[u8]) -> Vec<u8> {
    let mut ids = Ids::default();
    let mut out = ids.push(bytes);
    out.extend(ids.end());
    out
}

/// Writes chat ids as old-style ones in a plain body that comes in pieces,
/// holding back the end of a piece that may begin one (S-4.4).
#[derive(Debug, Default)]
pub(in crate::chat) struct Ids {
    held: Vec<u8>,
}

impl Ids {
    /// Takes `bytes`: what can be sent now.
    pub(in crate::chat) fn push(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.held.extend_from_slice(bytes);
        let mut out = Vec::with_capacity(self.held.len());
        let mut at = 0;
        while at < self.held.len() {
            let rest = &self.held[at..];
            if let Some(id) = CHAT_IDS.iter().find(|id| rest.starts_with(id)) {
                out.extend_from_slice(OLD_ID);
                at += id.len();
            } else if CHAT_IDS.iter().any(|id| id.starts_with(rest)) {
                break;
            } else {
                out.push(rest[0]);
                at += 1;
            }
        }
        self.held.drain(..at);
        out
    }

    /// The body ended: what was held back.
    pub(in crate::chat) fn end(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }
}

#[cfg(test)]
#[path = "shape-tests.rs"]
mod tests;
