//! Anthropic's event stream as OpenAI chunks (S-16.17), and its `error`
//! event in the contract's shape (S-16.22).
//!
//! Each chunk carries the message's id (`chatcmpl-anthropic` until
//! `message_start` gives it), the time the stream started and the public
//! model's name. An event's kind is its `event:` name, else its data's
//! `type`. `message_start` sends the assistant's role; text and thinking
//! deltas send `content` and `reasoning_content`; each `tool_use` block
//! gets the next tool index, and its argument pieces are sent under that
//! index (0 for a block not seen). The stop reason and token counts are
//! kept for the ending, sent once at `message_stop` or when the stream
//! ends: the `finish_reason` chunk, the usage chunk when asked, and
//! `data: [DONE]`. An `error` event is sent once in the contract's shape
//! and ends the stream with no `[DONE]`; nothing after it is sent.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::super::events::{DONE, Event};
use super::super::shapes::{chunk, stream_error, usage, usage_chunk};
use super::reply::finish_reason;

/// The id used until `message_start` gives the message's own (S-16.17).
const NO_ID: &str = "chatcmpl-anthropic";

/// Translates one Anthropic stream.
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
    /// `message_start`'s input token count.
    input: Option<u64>,
    /// `message_delta`'s output token count.
    output: Option<u64>,
    /// The `finish_reason` kept from `message_delta`.
    finish: Option<&'static str>,
    /// Each `tool_use` block's tool index, by Anthropic's block index.
    tools: HashMap<u64, u64>,
    /// The next tool index.
    next_tool: u64,
    /// Whether the stream is over.
    finished: bool,
}

impl Translator {
    /// A stream for the public model `model`, started at `created` (Unix
    /// seconds); `usage` when the chat asked for the usage chunk.
    pub(in crate::chat::online) fn new(model: &str, created: u64, usage: bool) -> Self {
        Self {
            id: NO_ID.to_owned(),
            created,
            model: model.to_owned(),
            usage,
            input: None,
            output: None,
            finish: None,
            tools: HashMap::new(),
            next_tool: 0,
            finished: false,
        }
    }

    /// What `event` sends, each an event written out.
    pub(in crate::chat::online) fn event(&mut self, event: &Event) -> Vec<String> {
        if self.finished {
            return Vec::new();
        }
        let data = event
            .data
            .as_deref()
            .and_then(|data| serde_json::from_str::<Value>(data).ok())
            .unwrap_or(Value::Null);
        let kind = event
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .or_else(|| data.get("type").and_then(Value::as_str))
            .unwrap_or_default();
        let number = |value: Option<&Value>| value.and_then(Value::as_u64);
        match kind {
            "message_start" => {
                let message = data.get("message");
                if let Some(id) = message.and_then(|m| m.get("id")).and_then(Value::as_str) {
                    id.clone_into(&mut self.id);
                }
                let usage = message.and_then(|m| m.get("usage"));
                if let Some(input) = number(usage.and_then(|u| u.get("input_tokens"))) {
                    self.input = Some(input);
                }
                vec![self.chunk(&json!({"role": "assistant", "content": ""}), None)]
            }
            "content_block_start" => self.block_start(&data),
            "content_block_delta" => self.delta(&data),
            "message_delta" => {
                let stop = data.get("delta").and_then(|d| d.get("stop_reason"));
                if let Some(stop) = stop {
                    self.finish = Some(finish_reason(stop.as_str()));
                }
                let output = data.get("usage").and_then(|u| u.get("output_tokens"));
                if let Some(output) = number(output) {
                    self.output = Some(output);
                }
                Vec::new()
            }
            "message_stop" => self.end(),
            "error" => {
                self.finished = true;
                vec![stream_error(data.get("error"))]
            }
            _ => Vec::new(),
        }
    }

    /// The provider's stream ended: the ending, unless already sent.
    pub(in crate::chat::online) fn end(&mut self) -> Vec<String> {
        if std::mem::replace(&mut self.finished, true) {
            return Vec::new();
        }
        let mut out = vec![self.chunk(&json!({}), Some(self.finish.unwrap_or("stop")))];
        if self.usage {
            let usage = usage(self.input, self.output);
            out.push(usage_chunk(&self.id, self.created, &self.model, &usage));
        }
        out.push(DONE.to_owned());
        out
    }

    /// Whether the stream is over (ended, or ended by an error event), so
    /// nothing more from the provider is read.
    pub(in crate::chat::online) fn finished(&self) -> bool {
        self.finished
    }

    /// `content_block_start`: a `tool_use` block gets the next tool index.
    fn block_start(&mut self, data: &Value) -> Vec<String> {
        let block = data.get("content_block");
        let field = |name: &str| block.and_then(|b| b.get(name));
        if field("type").and_then(Value::as_str) != Some("tool_use") {
            return Vec::new();
        }
        let index = self.next_tool;
        self.next_tool = self.next_tool.saturating_add(1);
        if let Some(block) = data.get("index").and_then(Value::as_u64) {
            self.tools.insert(block, index);
        }
        let call = json!({
            "index": index,
            "id": field("id").cloned().unwrap_or(Value::Null),
            "type": "function",
            "function": {
                "name": field("name").cloned().unwrap_or(Value::Null),
                "arguments": "",
            },
        });
        vec![self.chunk(&json!({"tool_calls": [call]}), None)]
    }

    /// `content_block_delta`: text, thinking and tool arguments.
    fn delta(&self, data: &Value) -> Vec<String> {
        let Some(delta) = data.get("delta") else {
            return Vec::new();
        };
        let text = |name: &str| delta.get(name).cloned().unwrap_or_else(|| json!(""));
        let sent = match delta.get("type").and_then(Value::as_str) {
            Some("text_delta") => json!({"content": text("text")}),
            Some("thinking_delta") => json!({"reasoning_content": text("thinking")}),
            Some("input_json_delta") => {
                let index = data
                    .get("index")
                    .and_then(Value::as_u64)
                    .and_then(|block| self.tools.get(&block).copied())
                    .unwrap_or(0);
                json!({"tool_calls": [{
                    "index": index,
                    "function": {"arguments": text("partial_json")},
                }]})
            }
            _ => return Vec::new(),
        };
        vec![self.chunk(&sent, None)]
    }

    /// One chunk with `delta` and `finish`, written out.
    fn chunk(&self, delta: &Value, finish: Option<&str>) -> String {
        chunk(&self.id, self.created, &self.model, delta, finish)
    }
}

#[cfg(test)]
#[path = "stream-tests.rs"]
mod tests;
