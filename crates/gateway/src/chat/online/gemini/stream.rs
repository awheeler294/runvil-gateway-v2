//! Gemini's event stream as OpenAI chunks (S-16.20), and an `error` object
//! in it in the contract's shape (S-16.22).
//!
//! Each `data:` JSON object is one event; data that is not JSON is
//! ignored. The first event sends the assistant's role; then its thought
//! parts as `reasoning_content`, its text as `content`, and each
//! `functionCall` as a whole tool call `call_<i>`, `i` counting across the
//! stream. Its `finishReason` and its latest `usageMetadata` are kept for
//! the ending, sent once when the stream ends: the `finish_reason` chunk
//! (`tool_calls` when any call was sent), the usage chunk when asked and
//! seen, and `data: [DONE]`. Data with an `error` object is sent once in
//! the contract's shape and ends the stream with no `[DONE]`; nothing
//! after it is sent.

use serde_json::{Value, json};

use super::super::events::{DONE, Event};
use super::super::shapes::{chunk, stream_error, usage_chunk};
use super::reply::{candidate, finish_reason, id, parts, tool_call, usage_of};

/// Translates one Gemini stream.
#[derive(Debug)]
pub(in crate::chat::online) struct Translator {
    /// The chunks' `id`.
    id: String,
    /// The chunks' `created`.
    created: u64,
    /// The public model's name.
    model: String,
    /// Whether the usage chunk is sent.
    usage: bool,
    /// Whether the first event's role was sent.
    started: bool,
    /// The latest `usageMetadata`.
    metadata: Option<Value>,
    /// The `finish_reason` kept from `finishReason`.
    finish: Option<&'static str>,
    /// The number of tool calls sent so far, the next one's index.
    calls: usize,
    /// Whether the stream is over.
    finished: bool,
}

impl Translator {
    /// A stream for the public model `model`, started at `created` (Unix
    /// seconds); `usage` when the chat asked for the usage chunk.
    pub(in crate::chat::online) fn new(model: &str, created: u64, usage: bool) -> Self {
        Self {
            id: id(created),
            created,
            model: model.to_owned(),
            usage,
            started: false,
            metadata: None,
            finish: None,
            calls: 0,
            finished: false,
        }
    }

    /// What `event` sends, each an event written out.
    pub(in crate::chat::online) fn event(&mut self, event: &Event) -> Vec<String> {
        let data = event
            .data
            .as_deref()
            .and_then(|data| serde_json::from_str::<Value>(data).ok());
        let Some(data) = data.filter(|_| !self.finished) else {
            return Vec::new();
        };
        if let Some(error) = data.get("error").filter(|e| e.is_object()) {
            self.finished = true;
            return vec![stream_error(Some(error))];
        }
        let mut out = Vec::new();
        if !std::mem::replace(&mut self.started, true) {
            out.push(self.chunk(&json!({"role": "assistant", "content": ""}), None));
        }
        let read = parts(&data);
        if !read.thought.is_empty() {
            out.push(self.chunk(&json!({"reasoning_content": read.thought}), None));
        }
        if !read.text.is_empty() {
            out.push(self.chunk(&json!({"content": read.text}), None));
        }
        for (name, arguments) in read.calls {
            let mut call = tool_call(self.calls, &name, &arguments);
            call["index"] = json!(self.calls);
            self.calls = self.calls.saturating_add(1);
            out.push(self.chunk(&json!({"tool_calls": [call]}), None));
        }
        let reason = candidate(&data).and_then(|c| c.get("finishReason"));
        if let Some(reason) = reason.and_then(Value::as_str) {
            self.finish = Some(finish_reason(Some(reason)));
        }
        if let Some(metadata) = data.get("usageMetadata") {
            self.metadata = Some(metadata.clone());
        }
        out
    }

    /// The provider's stream ended: the ending, unless already sent.
    pub(in crate::chat::online) fn end(&mut self) -> Vec<String> {
        if std::mem::replace(&mut self.finished, true) {
            return Vec::new();
        }
        let finish = if self.calls > 0 {
            "tool_calls"
        } else {
            self.finish.unwrap_or("stop")
        };
        let mut out = vec![self.chunk(&json!({}), Some(finish))];
        if self.usage
            && let Some(metadata) = &self.metadata
        {
            let usage = usage_of(Some(metadata));
            out.push(usage_chunk(&self.id, self.created, &self.model, &usage));
        }
        out.push(DONE.to_owned());
        out
    }

    /// Whether the stream is over (ended, or ended by an error), so nothing
    /// more from the provider is read.
    pub(in crate::chat::online) fn finished(&self) -> bool {
        self.finished
    }

    /// One chunk with `delta` and `finish`, written out.
    fn chunk(&self, delta: &Value, finish: Option<&str>) -> String {
        chunk(&self.id, self.created, &self.model, delta, finish)
    }
}

#[cfg(test)]
#[path = "stream-tests.rs"]
mod tests;
