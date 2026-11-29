//! The fake llama-server's replies on `/v1/completions`, `/v1/responses`
//! and `/v1/messages`.
//!
//! - **Old-style completions:** a `text_completion` with a `chatcmpl-` id,
//!   as llama-server writes it. Streamed: one chunk per word of the text, a
//!   last chunk with `finish_reason` and `usage`, a usage chunk with no
//!   choices (both sent whether or not the request asked for its usage),
//!   then `data: [DONE]`.
//! - **Responses:** a `response` whose one message holds the text.
//!   Streamed: `response.created`, one `response.output_text.delta` per
//!   word, then `response.completed` with the whole response, each with its
//!   `event:` name, and, as OpenAI's own stream, no `data: [DONE]`.
//! - **Anthropic Messages:** a `message` whose one text block holds the
//!   text. Streamed: `message_start`, `content_block_start`, one
//!   `content_block_delta` per word, `content_block_stop`, `message_delta`
//!   and `message_stop`, each with its `event:` name and no
//!   `data: [DONE]`; "ending without `[DONE]`" leaves out `message_stop`.
//!
//! The holds, crashes and errors of [`super::Reply`] apply as on chat.

use serde_json::{Value, json};

use super::chat::{now, reply_id};

/// The route a reply is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    /// `POST /v1/chat/completions`.
    Chat,
    /// `POST /v1/completions`.
    Completion,
    /// `POST /v1/responses`.
    Responses,
    /// `POST /v1/messages`.
    Messages,
}

impl Format {
    /// The request field holding the prompt, for counting its tokens.
    pub(super) fn prompt_field(self) -> &'static str {
        match self {
            Self::Chat | Self::Messages => "messages",
            Self::Completion => "prompt",
            Self::Responses => "input",
        }
    }
}

/// The plain reply on `format`'s route (not chat) with `content`.
pub(super) fn plain(format: Format, model: &str, content: &str, usage: &Value) -> Value {
    match format {
        Format::Responses => response(&reply_id(), model, content, usage, "completed"),
        Format::Messages => message(model, content, usage),
        Format::Chat | Format::Completion => json!({
            "id": reply_id(),
            "object": "text_completion",
            "created": now(),
            "model": model,
            "system_fingerprint": "b1-fake",
            "choices": [{"index": 0, "text": content, "logprobs": null, "finish_reason": "stop"}],
            "usage": usage,
        }),
    }
}

/// Each event of a streamed reply on `format`'s route (not chat), in order,
/// without its blank line.
pub(super) fn events(format: Format, model: &str, content: &str, usage: &Value) -> Vec<String> {
    let id = reply_id();
    let words = content.split_inclusive(' ');
    if format == Format::Messages {
        return message_events(model, content, usage);
    }
    if format == Format::Responses {
        let named = |name: &str, data: Value| format!("event: {name}\ndata: {data}");
        let mut events = vec![named(
            "response.created",
            json!({"type": "response.created", "response": response(&id, model, "", &Value::Null, "in_progress")}),
        )];
        for word in words {
            events.push(named(
                "response.output_text.delta",
                json!({"type": "response.output_text.delta", "item_id": "msg_fake",
                    "output_index": 0, "content_index": 0, "delta": word}),
            ));
        }
        events.push(named(
            "response.completed",
            json!({"type": "response.completed", "response": response(&id, model, content, usage, "completed")}),
        ));
        return events;
    }
    let created = now();
    let chunk = |text: &str, finish: Value, usage: Option<&Value>| {
        let mut chunk = json!({
            "id": id, "object": "text_completion", "created": created, "model": model,
            "choices": [{"index": 0, "text": text, "logprobs": null, "finish_reason": finish}],
        });
        if let Some(usage) = usage {
            chunk["usage"] = usage.clone();
        }
        format!("data: {chunk}")
    };
    let mut events: Vec<String> = words.map(|word| chunk(word, Value::Null, None)).collect();
    events.push(chunk("", json!("stop"), Some(usage)));
    events.push(format!(
        "data: {}",
        json!({"id": id, "object": "text_completion", "created": created, "model": model,
            "choices": [], "usage": usage})
    ));
    events.push("data: [DONE]".to_owned());
    events
}

/// A Responses `response` with `status`, its message holding `content`.
fn response(id: &str, model: &str, content: &str, usage: &Value, status: &str) -> Value {
    let id = id.replace("chatcmpl-", "resp_");
    json!({
        "id": id,
        "object": "response",
        "created_at": now(),
        "status": status,
        "model": model,
        "output": [{"type": "message", "id": "msg_fake", "status": status, "role": "assistant",
            "content": [{"type": "output_text", "text": content, "annotations": []}]}],
        "usage": usage,
    })
}

/// The Anthropic usage of the chat `usage`.
fn anthropic_usage(usage: &Value) -> Value {
    json!({"input_tokens": usage["prompt_tokens"], "output_tokens": usage["completion_tokens"]})
}

/// An Anthropic `message` holding `content`.
fn message(model: &str, content: &str, usage: &Value) -> Value {
    json!({
        "id": reply_id().replace("chatcmpl-", "msg_"),
        "type": "message",
        "role": "assistant",
        "model": model,
        "content": [{"type": "text", "text": content}],
        "stop_reason": "end_turn",
        "stop_sequence": null,
        "usage": anthropic_usage(usage),
    })
}

/// Each event of an Anthropic stream of `content`, `message_stop` last.
fn message_events(model: &str, content: &str, usage: &Value) -> Vec<String> {
    let named = |name: &str, data: Value| {
        format!(
            "event: {name}
data: {data}"
        )
    };
    let mut start = message(model, "", usage);
    start["content"] = json!([]);
    start["stop_reason"] = Value::Null;
    let mut events = vec![
        named(
            "message_start",
            json!({"type": "message_start", "message": start}),
        ),
        named(
            "content_block_start",
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
        ),
    ];
    for word in content.split_inclusive(' ') {
        events.push(named(
            "content_block_delta",
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": word}}),
        ));
    }
    events.push(named(
        "content_block_stop",
        json!({"type": "content_block_stop", "index": 0}),
    ));
    events.push(named(
        "message_delta",
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": null},
            "usage": {"output_tokens": usage["completion_tokens"]}}),
    ));
    events.push(named("message_stop", json!({"type": "message_stop"})));
    events
}
