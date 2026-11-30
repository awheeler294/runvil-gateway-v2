//! Anthropic's and Gemini's replies translated on their way to the caller
//! (S-16.16, S-16.17, S-16.19 to S-16.21), each through its [`Provider`].
//!
//! Which translation runs follows the reply's `Content-Type` (decision
//! 463): an event stream is translated as it arrives, through the shared
//! relay ([`Fetched::Translated`]); anything else is read whole, at most
//! 16 MiB, within the first-word and stall limits (decision 462), and
//! translated before anything is sent ([`Fetched::Whole`]). A body that
//! breaks off is 502 `upstream_transport`; one that is not JSON, or is
//! larger than 16 MiB, is 502 `upstream_protocol`. A body whose first bytes
//! are late is 504 `first_token_timeout` (S-8.5); one that stalls is 504
//! `stream_stall_timeout` (S-8.6; proposed, the spec names no status for a
//! translated reply that stalls before anything is sent).

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::http::StatusCode;
use serde_json::Value;
use tokio::time::Instant;

use super::events::{Event, Reader};
use super::{anthropic, failed, gemini};
use crate::chat::limits::{Clock, Expired, sleep_until};
use crate::chat::stream::Translation;
use crate::chat::upstream::Fetched;
use crate::http::error::{ApiError, ErrorType};

/// The most of a plain reply read for translation (decision 462).
const WHOLE_LIMIT: usize = 16 * 1024 * 1024;

/// One provider's translation: its plain reply, and its stream's
/// translator.
pub(super) trait Provider: Send + fmt::Debug + 'static {
    /// A stream for the public model `model`, started at `created`;
    /// `usage` when the chat asked for the usage chunk.
    fn start(model: &str, created: u64, usage: bool) -> Self;
    /// The plain reply `answer` as a chat completion.
    fn reply(answer: &Value, model: &str, created: u64) -> Value;
    /// What one of the stream's events sends.
    fn event(&mut self, event: &Event) -> Vec<String>;
    /// The stream ended: what is left to send.
    fn end(&mut self) -> Vec<String>;
    /// Whether the stream is over.
    fn finished(&self) -> bool;
}

impl Provider for anthropic::stream::Translator {
    fn start(model: &str, created: u64, usage: bool) -> Self {
        Self::new(model, created, usage)
    }
    fn reply(answer: &Value, model: &str, created: u64) -> Value {
        anthropic::reply::reply(answer, model, created)
    }
    fn event(&mut self, event: &Event) -> Vec<String> {
        Self::event(self, event)
    }
    fn end(&mut self) -> Vec<String> {
        Self::end(self)
    }
    fn finished(&self) -> bool {
        Self::finished(self)
    }
}

impl Provider for gemini::stream::Translator {
    fn start(model: &str, created: u64, usage: bool) -> Self {
        Self::new(model, created, usage)
    }
    fn reply(answer: &Value, model: &str, created: u64) -> Value {
        gemini::reply::reply(answer, model, created)
    }
    fn event(&mut self, event: &Event) -> Vec<String> {
        Self::event(self, event)
    }
    fn end(&mut self) -> Vec<String> {
        Self::end(self)
    }
    fn finished(&self) -> bool {
        Self::finished(self)
    }
}

/// The reply `fetching` gives for the public model `name`, translated from
/// `P`'s format within `clock`'s limits; `usage` when the chat asked for
/// the usage chunk.
pub(super) async fn translated<P: Provider, F>(
    fetching: F,
    clock: Clock,
    name: String,
    usage: bool,
) -> Result<Fetched, ApiError>
where
    F: Future<Output = Result<Fetched, ApiError>>,
{
    let created = now();
    match fetching.await? {
        Fetched::Passed {
            reply,
            streamed: true,
        } => Ok(Fetched::Translated {
            reply,
            translation: Box::new(ProviderStream {
                reader: Reader::default(),
                translator: P::start(&name, created, usage),
            }),
        }),
        Fetched::Passed { reply: body, .. } => {
            let bytes = read_whole(body, clock, &name).await?;
            let answer: Value = serde_json::from_slice(&bytes)
                .map_err(|error| unreadable(&name, &error.to_string()))?;
            Ok(Fetched::Whole(Bytes::from(
                P::reply(&answer, &name, created).to_string(),
            )))
        }
        other => Ok(other),
    }
}

/// A provider's event stream, read (S-16.23) and translated (S-16.17,
/// S-16.20).
#[derive(Debug)]
struct ProviderStream<P> {
    reader: Reader,
    translator: P,
}

impl<P: Provider> Translation for ProviderStream<P> {
    fn push(&mut self, bytes: &[u8]) -> (bool, Vec<String>) {
        let events = self.reader.push(bytes);
        let mut sent = Vec::new();
        for event in &events {
            sent.extend(self.translator.event(event));
        }
        let spoke = events.iter().any(|event| event.data.is_some());
        (spoke, sent)
    }

    fn end(&mut self) -> Vec<String> {
        let mut sent = Vec::new();
        for event in self.reader.finish() {
            sent.extend(self.translator.event(&event));
        }
        sent.extend(self.translator.end());
        sent
    }

    fn finished(&self) -> bool {
        self.translator.finished()
    }
}

/// `reply`'s whole body for the model `name`, within `clock`'s limits.
async fn read_whole(
    mut reply: reqwest::Response,
    mut clock: Clock,
    name: &str,
) -> Result<Vec<u8>, ApiError> {
    let mut bytes = Vec::new();
    loop {
        let limit = clock.next();
        tokio::select! {
            chunk = reply.chunk() => match chunk {
                Ok(Some(chunk)) => {
                    if chunk.is_empty() {
                        continue;
                    }
                    clock.first_word(Instant::now());
                    if bytes.len().saturating_add(chunk.len()) > WHOLE_LIMIT {
                        return Err(unreadable(name, "the reply is larger than 16 MiB"));
                    }
                    bytes.extend_from_slice(&chunk);
                }
                Ok(None) => return Ok(bytes),
                Err(error) => return Err(failed(name, &error)),
            },
            () = sleep_until(limit.map(|(at, _)| at)) => {
                return Err(match limit.map_or(Expired::Stall, |(_, which)| which) {
                    Expired::FirstWord => clock.late_headers(),
                    Expired::Stall => {
                        let (message, code) = clock.message(Expired::Stall);
                        ApiError::new(StatusCode::GATEWAY_TIMEOUT, ErrorType::Server, code, message)
                    }
                });
            }
        }
    }
}

/// The 502 `upstream_protocol` with `detail` (S-16.21).
fn unreadable(name: &str, detail: &str) -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        ErrorType::Server,
        "upstream_protocol",
        format!("could not read the reply from the provider for model {name}: {detail}"),
    )
}

/// Now, in Unix seconds.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
#[path = "translate-tests.rs"]
mod tests;
