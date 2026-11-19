//! Passing a model server's reply body on as it arrives (S-4.2).
//!
//! A task of its own reads the model server's body; when the caller goes
//! away, the task drops the model server's reply, so the model server stops
//! working on it (S-4.2).
//!
//! An event stream is split into its events (each ends at a blank line,
//! `\n\n` or `\r\n\r\n`), and each whole event is passed on as it came, so
//! the Gateway can add comments between events and replace error events:
//! - `: keep-alive` after each [`Relay::keepalive`] without anything from
//!   the model server, only between events (S-8.1);
//! - the model server's own error event in the contract's shape, which then
//!   ends the stream (S-8.8, C-4.3);
//! - a stream that breaks, or ends without `data: [DONE]` and without an
//!   error event of its own, ends with the Gateway's `upstream_transport`
//!   error event (S-8.7, C-4.3).
//!
//! A plain reply is passed on as it arrives; one that breaks is cut off.
//! A streamed request whose reply is slow gets an early stream first
//! ([`early`], S-8.2).
//!
//! [`Relay::keepalive`]: super::Relay

use std::collections::VecDeque;
use std::convert::Infallible;
use std::io;
use std::time::Duration;

use axum::body::{Body, Bytes};
use serde_json::{Map, Value, json};
use tokio::sync::mpsc;

use super::upstream::{Fetched, Pending};
use crate::startup::causes;

/// The comment sent while the model server is silent (S-8.1).
const KEEP_ALIVE: &[u8] = b": keep-alive\n\n";

/// How many pieces of the model server's body may wait unread.
const BACKLOG: usize = 16;

/// What the reading task hands on.
#[derive(Debug)]
enum Piece {
    /// More of the body.
    Bytes(Bytes),
    /// The body broke, for this reason.
    Broke(String),
    /// The body ended.
    End,
}

/// Starts the task reading `reply`'s body; the pieces come out of the
/// receiver.
fn read(mut reply: reqwest::Response) -> mpsc::Receiver<Piece> {
    let (sender, receiver) = mpsc::channel(BACKLOG);
    tokio::spawn(async move {
        loop {
            let piece = tokio::select! {
                () = sender.closed() => return,
                chunk = reply.chunk() => match chunk {
                    Ok(Some(bytes)) => Piece::Bytes(bytes),
                    Ok(None) => Piece::End,
                    Err(error) => Piece::Broke(causes(&error)),
                },
            };
            let last = !matches!(piece, Piece::Bytes(_));
            if sender.send(piece).await.is_err() || last {
                return;
            }
        }
    });
    receiver
}

/// A plain reply's body, passed on as it arrives; one that breaks is cut
/// off (the connection is closed mid-body).
pub(super) fn plain(reply: reqwest::Response) -> Body {
    let pieces = read(reply);
    let stream = futures_util::stream::unfold(pieces, |mut pieces| async move {
        match pieces.recv().await? {
            Piece::Bytes(bytes) => Some((Ok(bytes), pieces)),
            Piece::Broke(reason) => Some((Err(io::Error::other(reason)), pieces)),
            Piece::End => None,
        }
    });
    Body::from_stream(stream)
}

/// Where an early stream is (S-8.2).
#[derive(Debug)]
enum Early {
    /// Just started: a keep-alive goes out at once, with the headers.
    Start(Pending, Duration, String),
    /// Waiting for the model server's reply or error.
    Waiting(Pending, Duration, String),
    /// Relaying its event stream.
    Events(Events),
    /// Relaying a reply that is not a stream, as its bytes.
    Plain(mpsc::Receiver<Piece>),
    /// Sending what is left.
    Ending(VecDeque<Bytes>),
}

/// The body of an early stream for the model `model` (S-8.2): a
/// keep-alive at once and after each `keepalive` while `pending` is on its
/// way; then the reply's stream, relayed as [`events`] relays it, or a
/// reply that is not a stream as its bytes; or the error as one event
/// (`data: {"error": <the envelope's error object>}`), then
/// `data: [DONE]`.
pub(super) fn early(pending: Pending, keepalive: Duration, model: &str) -> Body {
    let state = Early::Start(pending, keepalive, model.to_owned());
    let stream = futures_util::stream::unfold(Some(state), |state| async move {
        let mut state = state?;
        loop {
            state = match state {
                Early::Start(pending, keepalive, model) => {
                    let next = Early::Waiting(pending, keepalive, model);
                    return Some((Ok(Bytes::from_static(KEEP_ALIVE)), Some(next)));
                }
                Early::Waiting(mut pending, keepalive, model) => {
                    match pending.wait(keepalive).await {
                        None => {
                            let next = Early::Waiting(pending, keepalive, model);
                            return Some((Ok(Bytes::from_static(KEEP_ALIVE)), Some(next)));
                        }
                        Some(Ok(Fetched {
                            reply,
                            streamed: true,
                        })) => Early::Events(Events::new(read(reply), keepalive, &model)),
                        Some(Ok(Fetched { reply, .. })) => Early::Plain(read(reply)),
                        Some(Err(error)) => {
                            let event = json!({"error": error.object()});
                            Early::Ending(VecDeque::from([
                                Bytes::from(format!("data: {event}\n\n")),
                                Bytes::from_static(b"data: [DONE]\n\n"),
                            ]))
                        }
                    }
                }
                Early::Events(mut events) => {
                    let bytes = events.next().await?;
                    return Some((Ok(bytes), Some(Early::Events(events))));
                }
                Early::Plain(mut pieces) => {
                    return match pieces.recv().await? {
                        Piece::Bytes(bytes) => Some((Ok(bytes), Some(Early::Plain(pieces)))),
                        Piece::Broke(reason) => Some((Err(io::Error::other(reason)), None)),
                        Piece::End => None,
                    };
                }
                Early::Ending(mut left) => {
                    let bytes = left.pop_front()?;
                    return Some((Ok(bytes), Some(Early::Ending(left))));
                }
            };
        }
    });
    Body::from_stream(stream)
}

/// An event-stream reply's body for the model `model` (S-8.1, S-8.7,
/// S-8.8).
pub(super) fn events(reply: reqwest::Response, keepalive: Duration, model: &str) -> Body {
    let state = Events::new(read(reply), keepalive, model);
    let stream = futures_util::stream::unfold(state, |mut state| async move {
        let bytes = state.next().await?;
        Some((Ok::<Bytes, Infallible>(bytes), state))
    });
    Body::from_stream(stream)
}

/// The state of a relayed event stream.
#[derive(Debug)]
struct Events {
    pieces: mpsc::Receiver<Piece>,
    keepalive: Duration,
    model: String,
    splitter: Splitter,
    out: VecDeque<Bytes>,
    /// Whether the last bytes passed on ended an event.
    at_boundary: bool,
    /// Whether `data: [DONE]` or an error event was passed on.
    ended_well: bool,
    /// Whether nothing more is to be read.
    finished: bool,
}

impl Events {
    fn new(pieces: mpsc::Receiver<Piece>, keepalive: Duration, model: &str) -> Self {
        Self {
            pieces,
            keepalive,
            model: model.to_owned(),
            splitter: Splitter::default(),
            out: VecDeque::new(),
            at_boundary: true,
            ended_well: false,
            finished: false,
        }
    }

    /// The next bytes to send; `None` at the end.
    async fn next(&mut self) -> Option<Bytes> {
        loop {
            if let Some(bytes) = self.out.pop_front() {
                return Some(bytes);
            }
            if self.finished {
                return None;
            }
            match tokio::time::timeout(self.keepalive, self.pieces.recv()).await {
                // Silence: a comment, only between events (S-8.1).
                Err(_) => {
                    if self.at_boundary && self.splitter.is_empty() {
                        self.send(Bytes::from_static(KEEP_ALIVE));
                    }
                }
                Ok(Some(Piece::Bytes(bytes))) => {
                    for event in self.splitter.push(&bytes) {
                        self.event(event);
                        if self.finished {
                            break;
                        }
                    }
                }
                Ok(Some(Piece::Broke(reason))) => self.broke(&reason),
                Ok(Some(Piece::End) | None) => self.end(),
            }
        }
    }

    /// Queues `bytes` to be sent.
    fn send(&mut self, bytes: Bytes) {
        if !bytes.is_empty() {
            self.at_boundary = bytes.ends_with(b"\n\n") || bytes.ends_with(b"\r\n\r\n");
            self.out.push_back(bytes);
        }
    }

    /// Passes on one event from the model server.
    fn event(&mut self, event: Vec<u8>) {
        match data(&event).as_deref() {
            Some("[DONE]") => {
                self.ended_well = true;
                self.send(Bytes::from(event));
            }
            Some(data) => match error_event(&event, data) {
                Some(replaced) => {
                    self.send(Bytes::from(replaced));
                    self.ended_well = true;
                    self.finished = true;
                }
                None => self.send(Bytes::from(event)),
            },
            None => self.send(Bytes::from(event)),
        }
    }

    /// The model server's body broke: the Gateway's error event (S-8.7),
    /// unless `data: [DONE]` or an error event was already passed on. An
    /// unfinished event was never passed on and is dropped.
    fn broke(&mut self, reason: &str) {
        self.splitter = Splitter::default();
        if !self.ended_well {
            self.transport_error(reason);
        }
        self.finished = true;
    }

    /// The model server's body ended: what is left is passed on, then the
    /// Gateway's error event when it ended without `data: [DONE]` (S-8.7).
    fn end(&mut self) {
        let rest = self.splitter.take();
        if !rest.is_empty() {
            self.event(rest);
        }
        if !self.ended_well {
            self.transport_error("its reply ended without data: [DONE]");
        }
        self.finished = true;
    }

    /// Queues the `upstream_transport` error event (S-8.7), after a blank
    /// line when the last bytes did not end an event.
    fn transport_error(&mut self, detail: &str) {
        if !self.at_boundary {
            let last_newline = self.out.back().is_some_and(|bytes| bytes.ends_with(b"\n"));
            self.send(Bytes::from_static(if last_newline {
                b"\n"
            } else {
                b"\n\n"
            }));
        }
        let error = json!({"error": {
            "message": format!("could not reach llama-server for model {}: {detail}", self.model),
            "type": "server_error",
            "code": "upstream_transport",
        }});
        self.send(Bytes::from(format!("data: {error}\n\n")));
    }
}

/// Splits bytes into events.
#[derive(Debug, Default)]
struct Splitter {
    pending: Vec<u8>,
}

impl Splitter {
    /// Adds `bytes`; the events now whole, each with its blank line.
    fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.pending.extend_from_slice(bytes);
        let mut events = Vec::new();
        while let Some(end) = boundary(&self.pending) {
            events.push(self.pending.drain(..end).collect());
        }
        events
    }

    /// Whether nothing is held.
    fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Takes what is held.
    fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending)
    }
}

/// Where the first event in `bytes` ends, its blank line included.
fn boundary(bytes: &[u8]) -> Option<usize> {
    let find = |needle: &[u8]| {
        bytes
            .windows(needle.len())
            .position(|window| window == needle)
            .map(|at| at + needle.len())
    };
    match (find(b"\n\n"), find(b"\r\n\r\n")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// The data of `event`: its `data:` lines' values joined by line breaks;
/// `None` when it has none.
fn data(event: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(event);
    let lines: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|value| value.strip_prefix(' ').unwrap_or(value))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// `event` with its data `data` in the contract's shape, when it is the
/// model server's error event (S-8.8); `None` otherwise. Its other lines
/// keep their places, and its data becomes one line.
fn error_event(event: &[u8], data: &str) -> Option<Vec<u8>> {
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

#[cfg(test)]
#[path = "stream-tests.rs"]
mod tests;
