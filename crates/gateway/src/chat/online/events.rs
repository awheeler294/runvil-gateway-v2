//! Reading a provider's event stream, whatever its chunking (S-16.23), for
//! the translations of Anthropic's and Gemini's streams (S-16.17, S-16.20).
//!
//! The bytes are read as UTF-8 across pieces: a piece that ends inside a
//! character keeps those bytes for the next one, bytes left over at the end
//! become U+FFFD, and bytes invalid in themselves become U+FFFD (S-8.9).
//! `\r\n` and `\r` count as `\n`; a blank line ends an event; `event:`
//! names it (spaces trimmed); each `data:` line is taken with one leading
//! space removed, several joined with `\n`; comments and other fields are
//! ignored, and a block with neither a name nor data is not an event. A
//! last block without its blank line is read when the stream ends.

/// One event of a provider's stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Event {
    /// Its `event:` name, if any.
    pub(super) name: Option<String>,
    /// Its `data:` lines joined with `\n`, if any.
    pub(super) data: Option<String>,
}

/// Reads a provider's bytes into events.
#[derive(Debug, Default)]
pub(super) struct Reader {
    /// The last bytes of a character not yet whole (S-8.9).
    held: Vec<u8>,
    /// The line read so far.
    line: String,
    /// Whether the last character was `\r`, so a `\n` next ends the same
    /// line.
    after_cr: bool,
    /// The event read so far.
    event: Event,
}

impl Reader {
    /// Adds `bytes`; the events now whole.
    pub(super) fn push(&mut self, bytes: &[u8]) -> Vec<Event> {
        self.held.extend_from_slice(bytes);
        let text = decode(&mut self.held);
        let mut events = Vec::new();
        for character in text.chars() {
            let after_cr = std::mem::replace(&mut self.after_cr, character == '\r');
            match character {
                '\n' if after_cr => {}
                '\r' | '\n' => events.extend(self.line_end()),
                other => self.line.push(other),
            }
        }
        events
    }

    /// The stream ended: the events still held.
    pub(super) fn finish(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if !self.held.is_empty() {
            let rest = String::from_utf8_lossy(&std::mem::take(&mut self.held)).into_owned();
            events.extend(self.push(rest.as_bytes()));
        }
        if !self.line.is_empty() {
            events.extend(self.line_end());
        }
        events.extend(self.line_end());
        self.after_cr = false;
        events
    }

    /// The current line is whole: the event it ends, if any.
    fn line_end(&mut self) -> Option<Event> {
        let line = std::mem::take(&mut self.line);
        if line.is_empty() {
            let event = std::mem::take(&mut self.event);
            return (event.name.is_some() || event.data.is_some()).then_some(event);
        }
        let (field, value) = line.split_once(':')?;
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => {
                let name = value.trim();
                self.event.name = (!name.is_empty()).then(|| name.to_owned());
            }
            "data" => match &mut self.event.data {
                Some(data) => {
                    data.push('\n');
                    data.push_str(value);
                }
                None => self.event.data = Some(value.to_owned()),
            },
            _ => {}
        }
        None
    }
}

/// The text of `bytes`, bad bytes as U+FFFD; the last bytes of a character
/// not yet whole stay in `bytes` (S-8.9).
fn decode(bytes: &mut Vec<u8>) -> String {
    let mut text = String::new();
    let mut rest: &[u8] = bytes;
    loop {
        match std::str::from_utf8(rest) {
            Ok(whole) => {
                text.push_str(whole);
                rest = &[];
                break;
            }
            Err(error) => {
                let (good, after) = rest.split_at(error.valid_up_to());
                text.push_str(&String::from_utf8_lossy(good));
                if let Some(bad) = error.error_len() {
                    text.push(char::REPLACEMENT_CHARACTER);
                    rest = after.get(bad..).unwrap_or_default();
                } else {
                    rest = after;
                    break;
                }
            }
        }
    }
    let kept = rest.len();
    bytes.drain(..bytes.len() - kept);
    text
}

/// `json` written out as an event: `data: <json>` and a blank line.
pub(super) fn written(json: &serde_json::Value) -> String {
    format!("data: {json}\n\n")
}

/// The end marker: `data: [DONE]` and a blank line.
pub(super) const DONE: &str = "data: [DONE]\n\n";

/// A provider's error inside a translated stream, written out in the
/// contract's shape (S-16.22): `message`, and the `type` and `code` of
/// S-16.21's rule for the HTTP status `status` the error counts as.
pub(super) fn error_event(message: &str, status: u16) -> String {
    let (kind, code) = match status {
        429 => ("rate_limit_error", "upstream_rate_limited"),
        401 | 403 => ("authentication_error", "upstream_client_error"),
        400..=499 => ("invalid_request_error", "upstream_client_error"),
        _ => ("server_error", "upstream_error"),
    };
    written(&serde_json::json!({"error": {
        "message": message,
        "type": kind,
        "code": code,
    }}))
}

#[cfg(test)]
#[path = "events-tests.rs"]
mod tests;
