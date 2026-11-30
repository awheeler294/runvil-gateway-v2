//! The words both directions share (C-9.2, C-9.3): the protocol's fixed
//! values, a client event as read, the `error` event (S-23.10) and the
//! ids of server events, sessions and items. Ported from Vinnie's
//! `wire/vocabulary.rs`.

use serde_json::{Map, Value, json};

pub(super) const SESSION_OBJECT: &str = "realtime.transcription_session";
pub(super) const SESSION_TYPE: &str = "transcription";
pub(super) const AUDIO_TYPE: &str = "audio/pcm";
pub(super) const AUDIO_RATE: u32 = 24_000;
pub(super) const MODEL: &str = "realtime-transcribe";
/// The Runvil extension a session asks for to get the hypothesis event.
pub(super) const HYPOTHESIS_INCLUDE: &str = "item.input_audio_transcription.hypothesis";

/// A client event as read (C-9.2), with its `event_id` when it gave one.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(in crate::speech) enum ClientEvent {
    SessionUpdate {
        event_id: Option<String>,
        patch: SessionPatch,
    },
    Append {
        event_id: Option<String>,
        audio: String,
    },
    Commit {
        event_id: Option<String>,
    },
    Clear {
        event_id: Option<String>,
    },
}

/// What a `session.update` changes; `None` leaves that setting as it is.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(in crate::speech) struct SessionPatch {
    /// The transcription prompt.
    pub(super) prompt: Option<String>,
    /// Whether the session asks for the hypothesis event.
    pub(super) hypothesis: Option<bool>,
}

/// What a refusal says of the refused event's `event_id` (S-23.10).
#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) enum Correlation {
    /// The event gave none: the error has no `event_id`.
    Omitted,
    /// The event's `event_id` was not a (non-empty) string: `null`.
    Null,
    /// The event's own `event_id`.
    Client(String),
}

/// A refused client event, or a failure of the Gateway's own, as the
/// `error` event's `error` object (S-23.10, C-9.3).
#[derive(Debug, Clone, Eq, PartialEq)]
pub(in crate::speech) struct ClientError {
    kind: &'static str,
    code: &'static str,
    message: String,
    param: Option<String>,
    correlation: Correlation,
}

impl ClientError {
    pub(super) fn new(
        code: &'static str,
        message: impl Into<String>,
        param: Option<&str>,
        correlation: Correlation,
    ) -> Self {
        Self {
            kind: "invalid_request_error",
            code,
            message: message.into(),
            param: param.map(str::to_owned),
            correlation,
        }
    }

    /// An `invalid_request_error` for the client event `client_event_id`.
    pub(in crate::speech) fn request(
        code: &'static str,
        message: impl Into<String>,
        param: Option<&str>,
        client_event_id: Option<String>,
    ) -> Self {
        Self::new(
            code,
            message,
            param,
            client_event_id.map_or(Correlation::Omitted, Correlation::Client),
        )
    }

    /// An `overload_error`.
    pub(in crate::speech) fn overload(
        code: &'static str,
        message: impl Into<String>,
        param: Option<&str>,
        client_event_id: Option<String>,
    ) -> Self {
        Self {
            kind: "overload_error",
            ..Self::request(code, message, param, client_event_id)
        }
    }

    /// S-23.10's failure of the Gateway's own not tied to one item, also
    /// sent when the Gateway ends a session: always the fixed text.
    pub(in crate::speech) fn internal(client_event_id: Option<String>) -> Self {
        Self {
            kind: "server_error",
            ..Self::request(
                "internal_error",
                "Transcription failed",
                None,
                client_event_id,
            )
        }
    }

    /// The `error` event, under the server event id `event_id`.
    pub(in crate::speech) fn into_server_event(self, event_id: &str) -> Value {
        let mut error = Map::new();
        error.insert("type".to_owned(), Value::from(self.kind));
        error.insert("code".to_owned(), Value::from(self.code));
        error.insert("message".to_owned(), Value::from(self.message));
        if let Some(param) = self.param {
            error.insert("param".to_owned(), Value::from(param));
        }
        match self.correlation {
            Correlation::Omitted => {}
            Correlation::Null => {
                error.insert("event_id".to_owned(), Value::Null);
            }
            Correlation::Client(id) => {
                error.insert("event_id".to_owned(), Value::from(id));
            }
        }
        json!({"event_id": event_id, "type": "error", "error": error})
    }
}

/// A session's ids for server events, the session and items, each kind
/// counted on its own from 1, so no two share one (C-9.3).
#[derive(Debug, Default)]
pub(in crate::speech) struct IdGenerator {
    events: u64,
    sessions: u64,
    items: u64,
}

impl IdGenerator {
    /// A new server event id.
    pub(in crate::speech) fn event(&mut self) -> String {
        next("evt", &mut self.events)
    }

    /// A new session id.
    pub(in crate::speech) fn session(&mut self) -> String {
        next("sess", &mut self.sessions)
    }

    /// A new item id.
    pub(in crate::speech) fn item(&mut self) -> String {
        next("item", &mut self.items)
    }
}

fn next(kind: &str, counter: &mut u64) -> String {
    *counter += 1;
    format!("{kind}_{counter}")
}
