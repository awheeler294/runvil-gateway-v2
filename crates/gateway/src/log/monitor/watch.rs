//! A request's recording (S-21.17 to S-21.19, S-21.24): its reply carries
//! `X-Runvil-Monitor-Id`, and its body is read as it passes to the caller,
//! never held back: an event stream event by event, a whole reply (up to
//! 4 MiB) and an error answer (up to 64 KiB) read when they end. A row ends
//! `completed`, `error` (a status that is not 2xx, an error event, a body
//! that broke) or `cancelled` (`request_cancelled`, or the caller gone
//! before the end: the recording dropped first).

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::body::{Body, Bytes, HttpBody};
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use hyper::body::{Frame, SizeHint};
use serde_json::Value;

use super::Monitor;
use super::keep::{Shared, lock};
use super::reply::{Events, Failure, error_body};
use super::row::{Status, now_seconds};

/// The header naming a reply's row (S-21.24).
pub(crate) const HEADER: &str = "x-runvil-monitor-id";

/// The most of a whole reply read for the monitor (decision of 17.5);
/// a longer one passes on, its text not gathered.
const WHOLE_LIMIT: usize = 4 * 1024 * 1024;

/// The most of an error answer read for its message.
const ERROR_LIMIT: usize = 64 * 1024;

/// The recording of one request, from its arrival until its reply has been
/// sent; dropped before that, its row ends `cancelled`.
#[derive(Debug)]
pub(crate) struct Recording {
    monitor: Arc<Monitor>,
    row: Shared,
    open: bool,
    /// The bytes it holds of the monitor's gathering budget.
    held: usize,
}

impl Recording {
    /// The recording of `row`.
    pub(super) fn new(monitor: Arc<Monitor>, row: Shared) -> Self {
        Self {
            monitor,
            row,
            open: true,
            held: 0,
        }
    }

    /// Its row's id.
    pub(crate) fn id(&self) -> String {
        lock(&self.row).id.clone()
    }

    /// The request goes to the local model `name` (S-21.21's queue).
    pub(crate) fn chose_local(&self, name: &str) {
        lock(&self.row).local = Some(name.to_owned());
    }

    /// `response` with the row's id, its body recorded as it passes.
    pub(crate) fn reply(self, response: Response) -> Response {
        let (mut parts, body) = response.into_parts();
        if let Ok(id) = HeaderValue::from_str(&self.id()) {
            parts.headers.insert(HEADER, id);
        }
        let streamed = parts
            .headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/event-stream"));
        let read = if !parts.status.is_success() {
            Read::Failed(parts.status, Vec::new())
        } else if streamed {
            Read::Stream(Events::default())
        } else {
            Read::Whole(Some(Vec::new()))
        };
        // The server stops reading at a known length and drops the body
        // without asking for its end, so the row ends at the last byte.
        let left = parts
            .headers
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<usize>().ok());
        let mut watched = Watched {
            body,
            left,
            read,
            recording: Some(self),
        };
        // An empty body is never read: the row ends now.
        if watched.body.is_end_stream() {
            watched.ended(false);
        }
        // A body, not a stream, so its exact size (and Content-Length)
        // is kept for whole replies.
        Response::from_parts(parts, Body::new(watched))
    }

    /// Holds `wanted` bytes of the monitor's gathering budget, giving back
    /// what it held over; false, holding as before, when the budget has no
    /// room for more.
    fn hold(&mut self, wanted: usize) -> bool {
        let budget = &self.monitor.budget;
        if wanted <= self.held {
            budget.give(self.held - wanted);
        } else if !budget.take(wanted - self.held, self.monitor.limits.gathering) {
            return false;
        }
        self.held = wanted;
        true
    }

    /// Stops gathering: the row is marked cut and holds only its reply.
    fn cut(&mut self, reply: usize) {
        lock(&self.row).gathered.cut = true;
        tracing::debug!("the request monitor stopped gathering a reply: its memory is full");
        self.hold(reply.min(self.held));
    }

    /// Ends the row with `status` and `error`, giving back what it held.
    fn finish(&mut self, status: Status, error: Option<String>) {
        self.monitor.budget.give(std::mem::take(&mut self.held));
        if self.open {
            self.open = false;
            self.monitor.finish(&self.row, status, error);
        }
    }

    /// Ends the row as `failure` says, or completed.
    fn end(mut self, failure: Option<Failure>) {
        match failure {
            None => self.finish(Status::Completed, None),
            Some(failure) if failure.cancelled => {
                self.finish(Status::Cancelled, Some(failure.message));
            }
            Some(failure) => self.finish(Status::Error, Some(failure.message)),
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.finish(Status::Cancelled, None);
    }
}

/// How a reply's body is read.
enum Read {
    /// An event stream, event by event.
    Stream(Events),
    /// A whole reply, read at its end; `None` once past [`WHOLE_LIMIT`].
    Whole(Option<Vec<u8>>),
    /// An error answer, read at its end for its message.
    Failed(StatusCode, Vec<u8>),
    /// Not read: gathering stopped (with the status of an error answer).
    Off(Option<StatusCode>),
}

impl Read {
    /// The bytes it holds.
    fn held(&self) -> usize {
        match self {
            Self::Stream(events) => events.held(),
            Self::Whole(Some(buffer)) | Self::Failed(_, buffer) => buffer.len(),
            Self::Whole(None) | Self::Off(_) => 0,
        }
    }
}

/// A reply's body, passed on unchanged, its size included, while its
/// recording reads it.
struct Watched {
    body: Body,
    /// The bytes still to come, when the reply's length is known.
    left: Option<usize>,
    read: Read,
    recording: Option<Recording>,
}

impl Watched {
    /// Reads `bytes` as they pass.
    fn seen(&mut self, bytes: &[u8]) {
        let Some(recording) = self.recording.as_mut() else {
            return;
        };
        if matches!(self.read, Read::Off(_)) {
            return;
        }
        // Reading `bytes` grows what is held by at most twice their size.
        let reply = lock(&recording.row).gathered.reply.len();
        let wanted = (self.read.held() + reply).saturating_add(bytes.len().saturating_mul(2));
        if !recording.hold(wanted) {
            recording.cut(reply);
            let status = match &self.read {
                Read::Failed(status, _) => Some(*status),
                _ => None,
            };
            self.read = Read::Off(status);
            return;
        }
        let mut done = false;
        match &mut self.read {
            Read::Stream(events) => {
                let mut row = lock(&recording.row);
                let before = row.gathered.chars;
                events.push(bytes, &mut |data| {
                    if data == "[DONE]" {
                        done = true;
                    } else if let Ok(value) = serde_json::from_str::<Value>(data) {
                        done |= value["type"] == "message_stop";
                        row.gathered.event(&value);
                    }
                });
                if row.first_token_ms.is_none() && row.gathered.chars > before {
                    let elapsed = row.arrived.elapsed().as_millis();
                    row.first_token_ms = Some(u64::try_from(elapsed).unwrap_or(u64::MAX));
                }
                row.updated_at = now_seconds();
            }
            Read::Whole(kept) => {
                if let Some(buffer) = kept {
                    if buffer.len() + bytes.len() > WHOLE_LIMIT {
                        tracing::debug!(
                            "the request monitor did not gather a whole reply over {WHOLE_LIMIT} bytes"
                        );
                        *kept = None;
                    } else {
                        buffer.extend_from_slice(bytes);
                    }
                }
            }
            Read::Failed(_, buffer) => {
                let room = ERROR_LIMIT.saturating_sub(buffer.len());
                buffer.extend_from_slice(&bytes[..bytes.len().min(room)]);
            }
            Read::Off(_) => {}
        }
        let held = self.read.held() + lock(&recording.row).gathered.reply.len();
        recording.hold(held);
        // A stream past its end counts as ended, even if the caller leaves
        // before asking for the rest.
        if done {
            self.ended(false);
        }
    }

    /// The body ended, or broke with `broke`: the row ends.
    fn ended(&mut self, broke: bool) {
        let Some(recording) = self.recording.take() else {
            return;
        };
        let failure = match &mut self.read {
            Read::Failed(status, buffer) => Some(error_body(status.as_u16(), buffer)),
            Read::Off(Some(status)) => Some(error_body(status.as_u16(), &[])),
            _ if broke => Some(Failure {
                message: "The reply broke off before its end.".to_owned(),
                cancelled: false,
            }),
            Read::Off(None) => lock(&recording.row).gathered.failed.clone(),
            Read::Stream(events) => {
                let mut row = lock(&recording.row);
                events.end(&mut |data| {
                    if let Ok(value) = serde_json::from_str::<Value>(data) {
                        row.gathered.event(&value);
                    }
                });
                row.gathered.failed.clone()
            }
            Read::Whole(kept) => {
                if let Some(value) = kept
                    .take()
                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                {
                    lock(&recording.row).gathered.whole(&value);
                }
                None
            }
        };
        recording.end(failure);
    }
}

impl HttpBody for Watched {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        let polled = Pin::new(&mut self.body).poll_frame(cx);
        match &polled {
            Poll::Ready(Some(Ok(frame))) => {
                let Some(bytes) = frame.data_ref() else {
                    return polled;
                };
                self.seen(bytes);
                if let Some(left) = &mut self.left {
                    *left = left.saturating_sub(bytes.len());
                    if *left == 0 {
                        self.ended(false);
                    }
                }
            }
            Poll::Ready(Some(Err(_))) => self.ended(true),
            Poll::Ready(None) => self.ended(false),
            Poll::Pending => {}
        }
        polled
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

#[cfg(test)]
#[path = "watch-tests.rs"]
mod tests;
