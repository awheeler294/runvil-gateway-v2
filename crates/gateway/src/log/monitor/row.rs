//! A monitor row (S-21.15) and what the routes show of it. Previews are
//! cut at 360 characters, the reply at 12,000 and the error at 1,000, each
//! ending `...` when cut. The Gateway's key, the saved keys and the
//! sign-in cookie are hidden by their exact value when a row is read
//! (decision 579), before any cut, so a cut never shows part of one.

use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::Serialize;

use super::reply::Gathered;
use crate::log::mask::hide_values;

/// The longest preview, in characters (S-21.15).
pub(crate) const PREVIEW: usize = 360;

/// The longest reply kept, in characters (S-21.17).
pub(crate) const REPLY: usize = 12_000;

/// The longest error kept, in characters (S-21.15).
pub(crate) const ERROR: usize = 1_000;

/// The longest model name or stop reason shown, in characters.
pub(crate) const NAME: usize = 256;

/// How many characters more than shown are kept, so a key at the cut is
/// hidden whole before cutting.
pub(crate) const SLACK: usize = 1_024;

/// Where a row stands (S-21.19).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Status {
    /// Its reply has not been sent yet.
    Running,
    /// The reply ended normally.
    Completed,
    /// The reply was an error, carried an error event or broke.
    Error,
    /// The request was stopped, or the caller went away first.
    Cancelled,
}

/// One recorded request, as kept in memory.
#[derive(Debug)]
pub(crate) struct Row {
    /// `mon-` and 32 hexadecimal digits.
    pub(crate) id: String,
    /// The path asked.
    pub(crate) route: String,
    /// The `model` the request sent.
    pub(crate) model: Option<String>,
    /// Whether it came with the key or the sign-in cookie.
    pub(crate) with_key: bool,
    /// The local model chosen for it, for the queue (S-21.21); never shown.
    pub(crate) local: Option<String>,
    /// Where it stands.
    pub(crate) status: Status,
    /// When it arrived, in seconds since 1970.
    pub(crate) started_at: f64,
    /// When it last changed.
    pub(crate) updated_at: f64,
    /// When it ended.
    pub(crate) finished_at: Option<f64>,
    /// When it arrived, for the durations.
    pub(crate) arrived: Instant,
    /// When it ended, for the duration.
    pub(crate) ended: Option<Instant>,
    /// The full prompt text (S-21.16), until let go (S-21.20).
    pub(crate) prompt: Option<Arc<String>>,
    /// The prompt's first characters, enough for the preview with a key
    /// at its cut hidden whole.
    pub(crate) prompt_head: String,
    /// Whether [`Row::prompt_head`] is the whole prompt.
    pub(crate) prompt_whole: bool,
    /// What its reply gave so far (S-21.17, S-21.18).
    pub(crate) gathered: Gathered,
    /// For a stream: milliseconds from arrival to the first text.
    pub(crate) first_token_ms: Option<u64>,
    /// The error's message, at most [`ERROR`] and [`SLACK`] characters.
    pub(crate) error: Option<String>,
}

/// A row as the routes show it (S-21.15).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub(crate) struct Entry {
    /// `mon-` and 32 lower-case hexadecimal digits.
    pub(crate) id: String,
    /// The path asked.
    pub(crate) route: String,
    /// `POST`.
    pub(crate) method: String,
    /// The `model` the request sent, or null.
    pub(crate) model: Option<String>,
    /// Whether it came with the key or the sign-in cookie.
    pub(crate) with_key: bool,
    /// `request`.
    pub(crate) kind: String,
    /// `running`, `completed`, `error` or `cancelled`.
    pub(crate) status: Status,
    /// When it arrived, in seconds since 1970.
    pub(crate) started_at: f64,
    /// When it last changed, in seconds since 1970.
    pub(crate) updated_at: f64,
    /// When it ended, in seconds since 1970; null while running.
    pub(crate) finished_at: Option<f64>,
    /// Milliseconds to its end, or to now while running.
    pub(crate) duration_ms: u64,
    /// The prompt's first 360 characters.
    pub(crate) prompt_preview: String,
    /// The reply's first 360 characters.
    pub(crate) reply_preview: String,
    /// Whether the preview is shorter than the prompt, or the full prompt
    /// was let go.
    pub(crate) prompt_truncated: bool,
    /// Whether the reply passed 12,000 characters, or its gathering
    /// stopped to keep the monitor's memory within its limit.
    pub(crate) reply_truncated: bool,
    /// From the reply's usage, else the model server's timings.
    pub(crate) prompt_tokens: Option<u64>,
    /// From the reply's usage, else the model server's timings.
    pub(crate) completion_tokens: Option<u64>,
    /// Their sum when either is known.
    pub(crate) total_tokens: Option<u64>,
    /// The model server's `predicted_per_second`.
    pub(crate) tokens_per_second: Option<f64>,
    /// The model server's `prompt_per_second`.
    pub(crate) prompt_tokens_per_second: Option<f64>,
    /// The model server's `predicted_ms`.
    pub(crate) decode_ms: Option<f64>,
    /// For a stream: milliseconds from arrival to the first text.
    pub(crate) first_token_ms: Option<u64>,
    /// The first choice's `finish_reason`, or Anthropic's `stop_reason`.
    pub(crate) stop_reason: Option<String>,
    /// The error's message, at most 1,000 characters.
    pub(crate) error: Option<String>,
}

/// One row in full (S-21.22).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub(crate) struct Full {
    /// The row.
    #[serde(flatten)]
    pub(crate) entry: Entry,
    /// The gathered reply, at most 12,000 characters.
    pub(crate) reply: String,
    /// The prompt text, or null when not asked for or let go.
    pub(crate) prompt: Option<String>,
}

impl Row {
    /// The row as shown, keys `secrets` hidden, its duration to `now`
    /// while running.
    pub(crate) fn entry(&self, secrets: &[String], now: Instant) -> Entry {
        let head = hide_values(&self.prompt_head, secrets);
        let reply = hide_values(&self.gathered.reply, secrets);
        let numbers = &self.gathered;
        let prompt_tokens = numbers.usage[0].or(numbers.timings.prompt);
        let completion_tokens = numbers.usage[1].or(numbers.timings.predicted);
        let total_tokens = (prompt_tokens.is_some() || completion_tokens.is_some()).then(|| {
            prompt_tokens
                .unwrap_or(0)
                .saturating_add(completion_tokens.unwrap_or(0))
        });
        let to = self.ended.unwrap_or(now);
        Entry {
            id: self.id.clone(),
            route: self.route.clone(),
            method: "POST".to_owned(),
            model: self
                .model
                .as_deref()
                .map(|model| cut(&hide_values(model, secrets), NAME)),
            with_key: self.with_key,
            kind: "request".to_owned(),
            status: self.status,
            started_at: self.started_at,
            updated_at: self.updated_at,
            finished_at: self.finished_at,
            duration_ms: u64::try_from(to.saturating_duration_since(self.arrived).as_millis())
                .unwrap_or(u64::MAX),
            prompt_truncated: self.prompt.is_none()
                || !self.prompt_whole
                || head.chars().nth(PREVIEW).is_some(),
            prompt_preview: cut(&head, PREVIEW),
            reply_preview: cut(&reply, PREVIEW),
            reply_truncated: numbers.chars > REPLY || numbers.cut,
            prompt_tokens,
            completion_tokens,
            total_tokens,
            tokens_per_second: numbers.timings.predicted_per_second,
            prompt_tokens_per_second: numbers.timings.prompt_per_second,
            decode_ms: numbers.timings.predicted_ms,
            first_token_ms: self.first_token_ms,
            stop_reason: numbers
                .stop_reason
                .as_deref()
                .map(|reason| cut(&hide_values(reason, secrets), NAME)),
            error: self
                .error
                .as_deref()
                .map(|error| cut(&hide_values(error, secrets), ERROR)),
        }
    }

    /// The gathered reply as shown, keys `secrets` hidden.
    pub(crate) fn reply(&self, secrets: &[String]) -> String {
        cut(&hide_values(&self.gathered.reply, secrets), REPLY)
    }
}

/// `text` cut to `limit` characters: the first `limit - 3` and `...`.
pub(crate) fn cut(text: &str, limit: usize) -> String {
    if text.chars().nth(limit).is_none() {
        return text.to_owned();
    }
    let end = text
        .char_indices()
        .nth(limit.saturating_sub(3))
        .map_or(text.len(), |(at, _)| at);
    format!("{}...", &text[..end])
}

/// At most `limit` characters of `text`.
pub(crate) fn keep(text: &str, limit: usize) -> String {
    text.char_indices()
        .nth(limit)
        .map_or_else(|| text.to_owned(), |(at, _)| text[..at].to_owned())
}

/// Now, in seconds since 1970.
pub(crate) fn now_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64())
}
