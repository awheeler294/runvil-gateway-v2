//! How the fake provider's answers are sent (its Anthropic and Gemini
//! modes): cut into pieces (inside characters), paused between pieces, or
//! broken off.

use std::io;
use std::time::Duration;

use axum::body::{Body, Bytes};

/// How an answer's bytes are sent.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pacing {
    /// Pieces of this many bytes; 0 sends a stream event by event, and a
    /// plain body whole.
    pub(super) piece_bytes: usize,
    /// The stream's lines end with `\r\n` (a stream's events are found by
    /// their blank lines).
    pub(super) crlf: bool,
    /// The wait between pieces.
    pub(super) pause_ms: u64,
    /// The wait before the first piece.
    pub(super) first_pause_ms: u64,
    /// Break the connection after this many pieces.
    pub(super) break_after: Option<usize>,
}

/// The body's pieces: `piece_bytes` at a time, else a stream's events one by
/// one, else the whole.
pub(super) fn pieces(config: &Pacing, streamed: bool, text: String) -> Vec<Bytes> {
    let bytes = Bytes::from(text);
    if config.piece_bytes > 0 {
        return bytes
            .chunks(config.piece_bytes)
            .map(Bytes::copy_from_slice)
            .collect();
    }
    if !streamed {
        return vec![bytes];
    }
    let separator: &[u8] = if config.crlf { b"\r\n\r\n" } else { b"\n\n" };
    let mut out = Vec::new();
    let mut start = 0;
    while let Some(at) = bytes
        .get(start..)
        .and_then(|rest| rest.windows(separator.len()).position(|w| w == separator))
    {
        let end = start + at + separator.len();
        out.push(bytes.slice(start..end));
        start = end;
    }
    if start < bytes.len() {
        out.push(bytes.slice(start..));
    }
    out
}

/// A body sending `pieces` after `config`'s `first_pause_ms`, with its
/// `pause_ms` between them, broken off after its `break_after` pieces
/// when that is set.
pub(super) fn paced(pieces: Vec<Bytes>, config: &Pacing) -> Body {
    let break_after = config.break_after;
    let pause = Duration::from_millis(config.pause_ms);
    let first_pause = Duration::from_millis(config.first_pause_ms);
    let stream = futures_util::stream::unfold((pieces.into_iter(), 0usize), move |state| {
        async move {
            let (mut pieces, sent) = state;
            if sent == usize::MAX {
                return None;
            }
            if break_after.is_some_and(|limit| sent >= limit) {
                // Let what was sent go out before the connection breaks.
                tokio::time::sleep(Duration::from_millis(100)).await;
                let error = io::Error::new(io::ErrorKind::ConnectionAborted, "broken off as told");
                return Some((Err(error), (Vec::new().into_iter(), usize::MAX)));
            }
            let piece = pieces.next()?;
            let wait = if sent == 0 { first_pause } else { pause };
            if !wait.is_zero() {
                tokio::time::sleep(wait).await;
            }
            Some((Ok::<Bytes, io::Error>(piece), (pieces, sent + 1)))
        }
    });
    Body::from_stream(stream)
}
