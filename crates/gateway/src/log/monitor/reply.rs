//! The reply as gathered (S-21.17), its numbers (S-21.18) and how it ended
//! (S-21.19), read from what passes to the caller, piece by piece, with
//! fixed caps: chat text, old-style completion text, Anthropic `text_delta`
//! pieces and text blocks, and Responses `output_text` pieces; each tool
//! call adds `Tool call: <name>(<arguments>` on a line of its own.

use serde_json::Value;

use super::row::{NAME, REPLY, SLACK, keep};

/// The longest event line read, in bytes; a longer one is skipped.
pub(crate) const LINE_LIMIT: usize = 1024 * 1024;

/// What the model server's `timings` gave (S-21.18).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Timings {
    /// `prompt_n` plus `cache_n`.
    pub(crate) prompt: Option<u64>,
    /// `predicted_n`.
    pub(crate) predicted: Option<u64>,
    /// `predicted_per_second`.
    pub(crate) predicted_per_second: Option<f64>,
    /// `prompt_per_second`.
    pub(crate) prompt_per_second: Option<f64>,
    /// `predicted_ms`.
    pub(crate) predicted_ms: Option<f64>,
}

/// An error the reply carried (S-21.19).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    /// Its message.
    pub(crate) message: String,
    /// Whether it was S-8.7's or S-8.21's `request_cancelled`.
    pub(crate) cancelled: bool,
}

/// What a reply gave so far.
#[derive(Debug, Default, Clone)]
pub(crate) struct Gathered {
    /// The text, at most [`REPLY`] and [`SLACK`] characters.
    pub(crate) reply: String,
    /// How many characters [`Gathered::reply`] holds.
    kept: usize,
    /// How many characters the reply gave in all.
    pub(crate) chars: usize,
    /// The usage's prompt and completion tokens.
    pub(crate) usage: [Option<u64>; 2],
    /// The model server's timings.
    pub(crate) timings: Timings,
    /// The first choice's `finish_reason`, or Anthropic's `stop_reason`.
    pub(crate) stop_reason: Option<String>,
    /// The first error event.
    pub(crate) failed: Option<Failure>,
    /// Whether gathering stopped to keep the monitor within its memory.
    pub(crate) cut: bool,
}

impl Gathered {
    /// Takes one event of a streamed reply: OpenAI chat and completion
    /// chunks, Anthropic's events and the Responses events.
    pub(crate) fn event(&mut self, data: &Value) {
        if let Some(failure) = failure(data) {
            self.failed.get_or_insert(failure);
            return;
        }
        self.numbers(data);
        if let Some(choice) = Some(&data["choices"][0]).filter(|choice| choice.is_object()) {
            if let Some(delta) = choice.get("delta") {
                self.text(delta.get("content"));
                self.calls(delta.get("tool_calls"));
            }
            self.text(choice.get("text"));
            self.stop(choice.get("finish_reason"));
        }
        match data.get("type").and_then(Value::as_str) {
            Some("content_block_start") => {
                if let Some(block) = data.get("content_block") {
                    self.block(block, false);
                }
            }
            Some("content_block_delta") => {
                let delta = &data["delta"];
                self.text(delta.get("text"));
                self.text(delta.get("partial_json"));
            }
            Some("message_start") => self.numbers(&data["message"]),
            Some("message_delta") => self.stop(data["delta"].get("stop_reason")),
            Some("response.output_text.delta" | "response.function_call_arguments.delta") => {
                self.text(data.get("delta"));
            }
            Some("response.output_item.added") => {
                let item = &data["item"];
                if item["type"] == "function_call" {
                    self.tool_call(item["name"].as_str().unwrap_or_default());
                }
            }
            Some("response.completed") => self.numbers(&data["response"]),
            _ => {}
        }
    }

    /// Takes a whole reply: an OpenAI chat or completion, an Anthropic
    /// message or a Responses answer.
    pub(crate) fn whole(&mut self, data: &Value) {
        self.numbers(data);
        if let Some(choice) = Some(&data["choices"][0]).filter(|choice| choice.is_object()) {
            if let Some(message) = choice.get("message") {
                self.text(message.get("content"));
                self.calls(message.get("tool_calls"));
            }
            self.text(choice.get("text"));
            self.stop(choice.get("finish_reason"));
        }
        for block in data["content"].as_array().into_iter().flatten() {
            self.block(block, true);
        }
        self.stop(data.get("stop_reason"));
        for item in data["output"].as_array().into_iter().flatten() {
            match item["type"].as_str() {
                Some("message") => {
                    for part in item["content"].as_array().into_iter().flatten() {
                        if part["type"] == "output_text" {
                            self.text(part.get("text"));
                        }
                    }
                }
                Some("function_call") => {
                    self.tool_call(item["name"].as_str().unwrap_or_default());
                    self.text(item.get("arguments"));
                }
                _ => {}
            }
        }
    }

    /// Adds `text` when it is text, keeping at most [`REPLY`] and [`SLACK`]
    /// characters and counting all.
    fn text(&mut self, text: Option<&Value>) {
        let Some(Value::String(text)) = text else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let count = text.chars().count();
        self.chars = self.chars.saturating_add(count);
        let room = (REPLY + SLACK).saturating_sub(self.kept);
        if room == 0 {
            return;
        }
        if count <= room {
            self.reply.push_str(text);
        } else {
            self.reply.extend(text.chars().take(room));
        }
        self.kept += count.min(room);
    }

    /// Starts a tool call named `name`, on a line of its own.
    fn tool_call(&mut self, name: &str) {
        if self.chars > 0 {
            self.text(Some(&Value::from("\n")));
        }
        self.text(Some(&Value::from(format!("Tool call: {name}("))));
    }

    /// OpenAI's tool calls, whole or as stream pieces.
    fn calls(&mut self, calls: Option<&Value>) {
        for call in calls.and_then(Value::as_array).into_iter().flatten() {
            if let Some(name) = call["function"].get("name").and_then(Value::as_str) {
                self.tool_call(name);
            }
            self.text(call["function"].get("arguments"));
        }
    }

    /// An Anthropic content block; a whole one's tool input comes with it.
    fn block(&mut self, block: &Value, whole: bool) {
        match block["type"].as_str() {
            Some("text") => self.text(block.get("text")),
            Some("tool_use") => {
                self.tool_call(block["name"].as_str().unwrap_or_default());
                if whole && let Some(input) = block.get("input") {
                    self.text(Some(&Value::from(input.to_string())));
                }
            }
            _ => {}
        }
    }

    /// The first stop reason given.
    fn stop(&mut self, reason: Option<&Value>) {
        if self.stop_reason.is_none()
            && let Some(Value::String(reason)) = reason
        {
            self.stop_reason = Some(keep(reason, NAME + SLACK));
        }
    }

    /// The `usage` and `timings` in `data`, each count as last given.
    fn numbers(&mut self, data: &Value) {
        let whole = |value: &Value, names: [&str; 2]| {
            names
                .iter()
                .find_map(|name| value.get(*name).and_then(Value::as_u64))
        };
        if let Some(usage) = data.get("usage").filter(|usage| usage.is_object()) {
            if let Some(prompt) = whole(usage, ["prompt_tokens", "input_tokens"]) {
                self.usage[0] = Some(prompt);
            }
            if let Some(completion) = whole(usage, ["completion_tokens", "output_tokens"]) {
                self.usage[1] = Some(completion);
            }
        }
        if let Some(timings) = data.get("timings").filter(|timings| timings.is_object()) {
            let count = |name: &str| timings.get(name).and_then(Value::as_u64);
            let rate = |name: &str| timings.get(name).and_then(Value::as_f64);
            if let Some(prompt) = count("prompt_n") {
                self.timings.prompt = Some(prompt.saturating_add(count("cache_n").unwrap_or(0)));
            }
            let found = &mut self.timings;
            found.predicted = count("predicted_n").or(found.predicted);
            found.predicted_per_second =
                rate("predicted_per_second").or(found.predicted_per_second);
            found.prompt_per_second = rate("prompt_per_second").or(found.prompt_per_second);
            found.predicted_ms = rate("predicted_ms").or(found.predicted_ms);
        }
    }
}

/// The error an event's `data` carries, if any.
fn failure(data: &Value) -> Option<Failure> {
    let error = data.get("error")?;
    let message = match error {
        Value::String(message) => message.clone(),
        Value::Object(fields) => fields
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        _ => return None,
    };
    Some(Failure {
        message,
        cancelled: error["code"] == "request_cancelled",
    })
}

/// The error a reply with status `status` and body `body` carried: its
/// message, else the status.
pub(crate) fn error_body(status: u16, body: &[u8]) -> Failure {
    serde_json::from_slice::<Value>(body)
        .ok()
        .as_ref()
        .and_then(failure)
        .filter(|failure| !failure.message.is_empty())
        .unwrap_or_else(|| Failure {
            message: format!("The reply's status was {status}."),
            cancelled: false,
        })
}

/// Splits an event stream into its events' data, line by line, whatever
/// the pieces it comes in. A line longer than [`LINE_LIMIT`] is skipped,
/// and an event's data past it is dropped.
#[derive(Debug, Default)]
pub(crate) struct Events {
    line: Vec<u8>,
    skipping: bool,
    data: Option<String>,
}

impl Events {
    /// The bytes it holds.
    pub(crate) fn held(&self) -> usize {
        self.line.len() + self.data.as_ref().map_or(0, String::len)
    }

    /// Takes `bytes`, giving `each` the data of every event they end.
    pub(crate) fn push(&mut self, bytes: &[u8], each: &mut dyn FnMut(&str)) {
        for piece in bytes.split_inclusive(|byte| *byte == b'\n') {
            if !self.skipping {
                if self.line.len() + piece.len() > LINE_LIMIT {
                    self.skipping = true;
                    self.line.clear();
                } else {
                    self.line.extend_from_slice(piece);
                }
            }
            if piece.ends_with(b"\n") {
                if self.skipping {
                    self.skipping = false;
                } else {
                    let line = std::mem::take(&mut self.line);
                    self.line_ended(&line, each);
                }
            }
        }
    }

    /// The stream ended: the data of an event left unended.
    pub(crate) fn end(&mut self, each: &mut dyn FnMut(&str)) {
        if !self.skipping && !self.line.is_empty() {
            let line = std::mem::take(&mut self.line);
            self.line_ended(&line, each);
        }
        if let Some(data) = self.data.take() {
            each(&data);
        }
    }

    /// One whole line: a blank one ends the event.
    fn line_ended(&mut self, line: &[u8], each: &mut dyn FnMut(&str)) {
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            if let Some(data) = self.data.take() {
                each(&data);
            }
            return;
        }
        let Some(value) = line.strip_prefix(b"data:") else {
            return;
        };
        let value = value.strip_prefix(b" ").unwrap_or(value);
        let value = String::from_utf8_lossy(value);
        match &mut self.data {
            Some(data) if data.len() + value.len() < LINE_LIMIT => {
                data.push('\n');
                data.push_str(&value);
            }
            Some(_) => {}
            None => self.data = Some(value.into_owned()),
        }
    }
}

#[cfg(test)]
#[path = "reply-tests.rs"]
mod tests;
