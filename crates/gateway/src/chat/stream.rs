//! Passing a model server's reply body on as it arrives (S-4.2).
//!
//! A task of its own reads the model server's body; when the caller goes
//! away, or a time limit ends the reply, the task drops the model server's
//! reply, so the model server stops working on it (S-4.2, S-8.6).
//!
//! An event stream is split into its events (each ends at a blank line,
//! `\n\n` or `\r\n\r\n`), and each whole event is passed on as it came, so
//! the Gateway can add comments between events and replace error events:
//! - `: keep-alive` after each keep-alive interval without anything from
//!   the model server, only between events (S-8.1);
//! - the model server's own error event in the contract's shape, which then
//!   ends the stream (S-8.8, C-4.3);
//! - a stream that breaks, or ends without `data: [DONE]` and without an
//!   error event of its own, ends with the Gateway's `upstream_transport`
//!   error event (S-8.7, C-4.3);
//! - a first word that is late, or a stall between pieces, ends it with the
//!   Gateway's `first_token_timeout` or `stream_stall_timeout` error event
//!   (S-8.5, S-8.6, S-8.7; [`super::limits`]).
//!
//! A plain reply is passed on as it arrives; one that breaks, or runs out
//! of time the same way, is cut off. A streamed request whose reply is slow
//! gets an early stream first ([`early`], S-8.2).
//!
//! A provider's stream in another format goes through a [`Translation`]
//! instead of being split and passed on (S-16.17, S-16.23): its chunks get
//! the same keep-alives, time limits, caller-gone stop and error events. Any
//! whole event from the provider carrying `data:` is its first word
//! (decision 464, S-8.5, D-129); a stream
//! the translation ends (its ending, or the provider's error event) ends
//! well, and one that breaks ends with `upstream_transport` (S-8.7).

use std::collections::VecDeque;
use std::convert::Infallible;
use std::fmt;
use std::io;

use axum::body::{Body, Bytes};
use serde_json::json;
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::limits::{Clock, Expired, sleep_until};
use super::sse::{Splitter, data};
use super::upstream::{Fetched, Pending};
use crate::startup::causes;

mod errors;

use errors::error_event;

/// A provider's stream translated into OpenAI chunks as it arrives.
pub(super) trait Translation: Send + fmt::Debug {
    /// Takes the provider's `bytes`: whether they completed any event
    /// carrying `data:` (the first word, S-8.5), and the text to send.
    fn push(&mut self, bytes: &[u8]) -> (bool, Vec<String>);
    /// The provider's stream ended: the text left to send.
    fn end(&mut self) -> Vec<String>;
    /// Whether the translated stream is over, so nothing more is read.
    fn finished(&self) -> bool;
}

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
/// receiver. Closing or dropping the receiver drops `reply`.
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

/// A plain reply's body, passed on as it arrives within `clock`'s limits;
/// one that breaks or runs out of time is cut off (the connection is
/// closed mid-body).
pub(super) fn plain(reply: reqwest::Response, clock: Clock) -> Body {
    let state = Plain {
        pieces: read(reply),
        clock,
    };
    let stream = futures_util::stream::unfold(Some(state), |state| async move {
        let mut state = state?;
        match state.next().await? {
            Ok(bytes) => Some((Ok(bytes), Some(state))),
            Err(error) => Some((Err(error), None)),
        }
    });
    Body::from_stream(stream)
}

/// The state of a plain reply's body.
#[derive(Debug)]
struct Plain {
    pieces: mpsc::Receiver<Piece>,
    clock: Clock,
}

impl Plain {
    /// The next bytes; an error to cut the body off; `None` at its end.
    async fn next(&mut self) -> Option<Result<Bytes, io::Error>> {
        loop {
            let limit = self.clock.next();
            tokio::select! {
                biased;
                piece = self.pieces.recv() => return match piece? {
                    Piece::Bytes(bytes) if bytes.is_empty() => continue,
                    Piece::Bytes(bytes) => {
                        // A plain reply's bytes are all words: the first
                        // stops the first-word limit, each holds off a stall.
                        self.clock.first_word(Instant::now());
                        Some(Ok(bytes))
                    }
                    Piece::Broke(reason) => Some(Err(io::Error::other(reason))),
                    Piece::End => None,
                },
                () = sleep_until(limit.map(|(at, _)| at)) => {
                    self.pieces.close();
                    let (message, _) = self.clock.message(limit.map_or(Expired::Stall, |(_, which)| which));
                    return Some(Err(io::Error::other(message)));
                }
            }
        }
    }
}

/// Where an early stream is (S-8.2).
#[derive(Debug)]
enum Early {
    /// Just started: a keep-alive goes out at once, with the headers.
    Start(Pending, Clock, String),
    /// Waiting for the model server's reply or error.
    Waiting(Pending, Clock, String),
    /// Relaying its event stream.
    Events(Events),
    /// Relaying a reply that is not a stream, as its bytes.
    Plain(Plain),
    /// Sending what is left.
    Ending(VecDeque<Bytes>),
}

/// The body of an early stream (S-8.2), `model` naming what is reached
/// (`llama-server for model <name>`, or the provider): a
/// keep-alive at once and after each keep-alive interval while `pending`
/// is on its way; then the reply's stream, relayed as [`events`] relays
/// it, or a reply that is not a stream as its bytes, within `clock`'s
/// limits; or the error (a late first word's 504 included, S-8.5) as one
/// event (`data: {"error": <the envelope's error object>}`), then
/// `data: [DONE]`.
pub(super) fn early(pending: Pending, clock: Clock, model: &str) -> Body {
    let state = Early::Start(pending, clock, model.to_owned());
    let stream = futures_util::stream::unfold(Some(state), |state| async move {
        let mut state = state?;
        loop {
            state = match state {
                Early::Start(pending, clock, model) => {
                    let next = Early::Waiting(pending, clock, model);
                    return Some((Ok(Bytes::from_static(KEEP_ALIVE)), Some(next)));
                }
                Early::Waiting(mut pending, clock, model) => {
                    match pending.wait(clock.keepalive()).await {
                        None => {
                            let next = Early::Waiting(pending, clock, model);
                            return Some((Ok(Bytes::from_static(KEEP_ALIVE)), Some(next)));
                        }
                        Some(Ok(Fetched::Passed {
                            reply,
                            streamed: true,
                        })) => Early::Events(Events::new(read(reply), clock, &model)),
                        Some(Ok(Fetched::Passed { reply, .. })) => Early::Plain(Plain {
                            pieces: read(reply),
                            clock,
                        }),
                        Some(Ok(Fetched::Translated { reply, translation })) => Early::Events(
                            Events::new(read(reply), clock, &model).translating(translation),
                        ),
                        Some(Ok(Fetched::Whole(bytes))) => Early::Ending(VecDeque::from([bytes])),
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
                Early::Plain(mut plain) => {
                    return match plain.next().await? {
                        Ok(bytes) => Some((Ok(bytes), Some(Early::Plain(plain)))),
                        Err(error) => Some((Err(error), None)),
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

/// An event-stream reply's body for the model `model`, within `clock`'s
/// limits (S-8.1, S-8.5 to S-8.8), through `translation` when given.
pub(super) fn events(
    reply: reqwest::Response,
    clock: Clock,
    model: &str,
    translation: Option<Box<dyn Translation>>,
) -> Body {
    let mut state = Events::new(read(reply), clock, model);
    state.translation = translation;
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
    clock: Clock,
    model: String,
    splitter: Splitter,
    out: VecDeque<Bytes>,
    /// Since when nothing came and nothing was said (S-8.1).
    quiet_since: Instant,
    /// Whether the last bytes passed on ended an event.
    at_boundary: bool,
    /// Whether `data: [DONE]` or an error event was passed on.
    ended_well: bool,
    /// Whether nothing more is to be read.
    finished: bool,
    /// The translation the provider's stream goes through, if any.
    translation: Option<Box<dyn Translation>>,
}

impl Events {
    fn new(pieces: mpsc::Receiver<Piece>, clock: Clock, model: &str) -> Self {
        Self {
            pieces,
            clock,
            model: model.to_owned(),
            splitter: Splitter::default(),
            out: VecDeque::new(),
            quiet_since: Instant::now(),
            at_boundary: true,
            ended_well: false,
            finished: false,
            translation: None,
        }
    }

    /// The same stream, through `translation`.
    fn translating(mut self, translation: Box<dyn Translation>) -> Self {
        self.translation = Some(translation);
        self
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
            let keepalive_at = self.quiet_since.checked_add(self.clock.keepalive());
            let limit = self.clock.next();
            let wake = match (keepalive_at, limit) {
                (Some(keepalive_at), Some((at, _))) => Some(keepalive_at.min(at)),
                (keepalive_at, limit) => keepalive_at.or(limit.map(|(at, _)| at)),
            };
            tokio::select! {
                biased;
                piece = self.pieces.recv() => {
                    let now = Instant::now();
                    self.quiet_since = now;
                    match piece {
                        Some(Piece::Bytes(bytes)) => self.bytes(&bytes, now),
                        Some(Piece::Broke(reason)) => self.broke(&reason),
                        Some(Piece::End) | None => self.end(),
                    }
                }
                () = sleep_until(wake) => {
                    let now = Instant::now();
                    match limit {
                        Some((at, expired)) if at <= now => self.time_out(expired),
                        // Silence: a comment, only between events (S-8.1).
                        _ => {
                            if self.at_boundary && self.splitter.is_empty() {
                                self.send(Bytes::from_static(KEEP_ALIVE));
                            }
                            self.quiet_since = now;
                        }
                    }
                }
            }
        }
    }

    /// Takes `bytes` from the model server, come at `now`.
    fn bytes(&mut self, bytes: &[u8], now: Instant) {
        if bytes.is_empty() {
            return;
        }
        self.clock.piece(now);
        if let Some(translation) = self.translation.as_mut() {
            let (any, sent) = translation.push(bytes);
            let over = translation.finished();
            if any {
                self.clock.first_word(now);
            }
            self.send_all(sent);
            if over {
                self.ended_well = true;
                self.finished = true;
                self.pieces.close();
            }
            return;
        }
        for event in self.splitter.push(bytes) {
            self.event(event, now);
            if self.finished {
                break;
            }
        }
    }

    /// Queues each of `texts` to be sent.
    fn send_all(&mut self, texts: Vec<String>) {
        for text in texts {
            self.send(Bytes::from(text));
        }
    }

    /// Queues `bytes` to be sent.
    fn send(&mut self, bytes: Bytes) {
        if !bytes.is_empty() {
            self.at_boundary = bytes.ends_with(b"\n\n") || bytes.ends_with(b"\r\n\r\n");
            self.out.push_back(bytes);
        }
    }

    /// Passes on one event from the model server, come at `now`.
    fn event(&mut self, event: Vec<u8>, now: Instant) {
        let data = data(&event);
        self.clock.event(&event, now);
        match data.as_deref() {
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
        if let Some(translation) = self.translation.as_mut() {
            // A translated stream's ending is the translation's (S-16.17).
            let sent = translation.end();
            self.send_all(sent);
            self.ended_well = true;
            self.finished = true;
            return;
        }
        let rest = self.splitter.take();
        if !rest.is_empty() {
            self.event(rest, Instant::now());
        }
        if !self.ended_well {
            self.transport_error("its reply ended without data: [DONE]");
        }
        self.finished = true;
    }

    /// A limit ran out: the model server's reply is dropped, and the
    /// Gateway's error event is sent (S-8.5 to S-8.7), unless `data: [DONE]`
    /// or an error event was already passed on. An unfinished event was
    /// never passed on and is dropped.
    fn time_out(&mut self, expired: Expired) {
        self.pieces.close();
        self.splitter = Splitter::default();
        if !self.ended_well {
            let (message, code) = self.clock.message(expired);
            self.error_event(&message, code);
        }
        self.finished = true;
    }

    /// Queues the `upstream_transport` error event (S-8.7).
    fn transport_error(&mut self, detail: &str) {
        let message = format!("could not reach {}: {detail}", self.model);
        self.error_event(&message, "upstream_transport");
    }

    /// Queues the Gateway's error event with `message` and `code` (S-8.7),
    /// after a blank line when the last bytes did not end an event.
    fn error_event(&mut self, message: &str, code: &str) {
        if !self.at_boundary {
            let last_newline = self.out.back().is_some_and(|bytes| bytes.ends_with(b"\n"));
            self.send(Bytes::from_static(if last_newline {
                b"\n"
            } else {
                b"\n\n"
            }));
        }
        let error = json!({"error": {
            "message": message,
            "type": "server_error",
            "code": code,
        }});
        self.send(Bytes::from(format!("data: {error}\n\n")));
    }
}

#[cfg(test)]
#[path = "stream-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "stream-limits-tests.rs"]
mod limits_tests;

#[cfg(test)]
#[path = "stream-translate-tests.rs"]
mod translate_tests;
