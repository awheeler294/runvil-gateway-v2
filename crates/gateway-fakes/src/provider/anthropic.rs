//! The fake provider's Anthropic mode: `POST <any>/messages` answers as
//! Anthropic's Messages API does (<https://docs.anthropic.com/en/api/messages>),
//! a plain message or, with `"stream": true`, its event stream, made from
//! the test's choice of thinking, text, tool calls, stop reason and token
//! counts ([`AnthropicConfig`]).
//!
//! The answer's bytes can be cut into tiny pieces (inside a character),
//! written with `\r\n` line ends, paused between pieces, broken off, or
//! ended without `message_stop`; the stream can carry an `error` event, and
//! a plain answer can be a body that is not JSON.

use std::fmt::Write as _;
use std::io;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::http::answer;

/// One `tool_use` block of the fake's answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FakeToolUse {
    /// The block's `id`.
    pub id: String,
    /// The tool's `name`.
    pub name: String,
    /// The `input` as JSON text, in the pieces the stream sends
    /// (`input_json_delta`); joined, it is the plain message's `input`.
    pub input_pieces: Vec<String>,
}

/// What the Anthropic mode answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AnthropicConfig {
    /// The message's `id`; `msg_fake_1` when empty.
    pub id: String,
    /// The thinking text, in the stream's `thinking_delta` pieces.
    pub thinking: Vec<String>,
    /// The answer's text, in the stream's `text_delta` pieces; `Hello.`
    /// when there is no thinking, text or tool call.
    pub text: Vec<String>,
    /// The `tool_use` blocks, after the text.
    pub tools: Vec<FakeToolUse>,
    /// The `stop_reason`; `end_turn` when empty.
    pub stop_reason: String,
    /// `usage.input_tokens`.
    pub input_tokens: u64,
    /// `usage.output_tokens`.
    pub output_tokens: u64,
    /// Send the body in pieces of this many bytes (cutting inside
    /// characters); 0 sends a stream event by event, and a plain body whole.
    pub piece_bytes: usize,
    /// Write the stream's lines with `\r\n`.
    pub crlf: bool,
    /// Wait this long between pieces.
    pub pause_ms: u64,
    /// Wait this long, after the answer's headers, before the first piece.
    pub first_pause_ms: u64,
    /// End the stream without `message_stop`.
    pub no_message_stop: bool,
    /// Break the connection after this many pieces.
    pub break_after: Option<usize>,
    /// An `error` event's error object (`{"type", "message"}`), sent after
    /// the content in place of the stream's ending.
    pub error: Option<Value>,
    /// Answer a plain request with a body that is not JSON.
    pub not_json: bool,
    /// For a stream: blocks sent before `message_start`, each as written
    /// (its lines without the blank line that ends it, such as
    /// `event: ping` or `: note`), each a piece of its own when
    /// `piece_bytes` is 0.
    pub lead_in: Vec<String>,
}

/// The answer to a Messages request whose body is `body`.
pub(crate) fn answer_messages(config: &AnthropicConfig, body: &Value) -> Response {
    let model = body.get("model").cloned().unwrap_or(Value::Null);
    let streamed = body.get("stream") == Some(&Value::Bool(true));
    let (content_type, text) = if streamed {
        ("text/event-stream", stream(config, &model))
    } else if config.not_json {
        ("application/json", "<html>Bad gateway</html>".to_owned())
    } else {
        ("application/json", message(config, &model).to_string())
    };
    let pieces = pieces(config, streamed, text);
    answer(
        200,
        &[("content-type", content_type), ("request-id", "req_fake")],
        paced(pieces, config),
    )
}

/// The `text` blocks' pieces, `Hello.` when there is nothing else.
fn texts(config: &AnthropicConfig) -> Vec<String> {
    if config.text.is_empty() && config.thinking.is_empty() && config.tools.is_empty() {
        vec!["Hello.".to_owned()]
    } else {
        config.text.clone()
    }
}

fn id(config: &AnthropicConfig) -> &str {
    if config.id.is_empty() {
        "msg_fake_1"
    } else {
        &config.id
    }
}

fn stop_reason(config: &AnthropicConfig) -> &str {
    if config.stop_reason.is_empty() {
        "end_turn"
    } else {
        &config.stop_reason
    }
}

/// The plain message.
fn message(config: &AnthropicConfig, model: &Value) -> Value {
    let mut content = Vec::new();
    if !config.thinking.is_empty() {
        content.push(
            json!({"type": "thinking", "thinking": config.thinking.concat(),
            "signature": "sig"}),
        );
    }
    let text = texts(config);
    if !text.is_empty() {
        content.push(json!({"type": "text", "text": text.concat()}));
    }
    for tool in &config.tools {
        let input: Value =
            serde_json::from_str(&tool.input_pieces.concat()).unwrap_or_else(|_| json!({}));
        content.push(json!({"type": "tool_use", "id": tool.id, "name": tool.name,
            "input": input}));
    }
    json!({"id": id(config), "type": "message", "role": "assistant", "model": model,
        "content": content, "stop_reason": stop_reason(config), "stop_sequence": null,
        "usage": {"input_tokens": config.input_tokens, "output_tokens": config.output_tokens}})
}

/// The event stream's text.
fn stream(config: &AnthropicConfig, model: &Value) -> String {
    let mut events: Vec<(&str, Value)> = vec![
        (
            "message_start",
            json!({"type": "message_start", "message": {"id": id(config), "type": "message",
                "role": "assistant", "model": model, "content": [], "stop_reason": null,
                "stop_sequence": null,
                "usage": {"input_tokens": config.input_tokens, "output_tokens": 1}}}),
        ),
        ("ping", json!({"type": "ping"})),
    ];
    let mut index = 0;
    let mut block = |events: &mut Vec<(&str, Value)>, start: Value, deltas: Vec<Value>| {
        events.push((
            "content_block_start",
            json!({"type": "content_block_start", "index": index, "content_block": start}),
        ));
        for delta in deltas {
            events.push((
                "content_block_delta",
                json!({"type": "content_block_delta", "index": index, "delta": delta}),
            ));
        }
        events.push((
            "content_block_stop",
            json!({"type": "content_block_stop", "index": index}),
        ));
        index += 1;
    };
    if !config.thinking.is_empty() {
        let mut deltas: Vec<Value> = config
            .thinking
            .iter()
            .map(|piece| json!({"type": "thinking_delta", "thinking": piece}))
            .collect();
        deltas.push(json!({"type": "signature_delta", "signature": "sig"}));
        block(
            &mut events,
            json!({"type": "thinking", "thinking": ""}),
            deltas,
        );
    }
    let text = texts(config);
    if !text.is_empty() {
        let deltas = text
            .iter()
            .map(|piece| json!({"type": "text_delta", "text": piece}))
            .collect();
        block(&mut events, json!({"type": "text", "text": ""}), deltas);
    }
    for tool in &config.tools {
        let deltas = tool
            .input_pieces
            .iter()
            .map(|piece| json!({"type": "input_json_delta", "partial_json": piece}))
            .collect();
        block(
            &mut events,
            json!({"type": "tool_use", "id": tool.id, "name": tool.name, "input": {}}),
            deltas,
        );
    }
    if let Some(error) = &config.error {
        events.push(("error", json!({"type": "error", "error": error})));
    } else {
        events.push((
            "message_delta",
            json!({"type": "message_delta",
                "delta": {"stop_reason": stop_reason(config), "stop_sequence": null},
                "usage": {"output_tokens": config.output_tokens}}),
        ));
        if !config.no_message_stop {
            events.push(("message_stop", json!({"type": "message_stop"})));
        }
    }
    let end = if config.crlf { "\r\n" } else { "\n" };
    let lead_in = config
        .lead_in
        .iter()
        .fold(String::new(), |mut text, block| {
            let _ = write!(text, "{block}{end}{end}");
            text
        });
    events.iter().fold(lead_in, |mut text, (name, data)| {
        let _ = write!(text, "event: {name}{end}data: {data}{end}{end}");
        text
    })
}

/// The body's pieces: `piece_bytes` at a time, else a stream's events one by
/// one, else the whole.
fn pieces(config: &AnthropicConfig, streamed: bool, text: String) -> Vec<Bytes> {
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
fn paced(pieces: Vec<Bytes>, config: &AnthropicConfig) -> Body {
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{AnthropicConfig, FakeToolUse, message, pieces, stream};

    #[test]
    fn the_stream_and_the_message_carry_the_same_answer() {
        let config = AnthropicConfig {
            thinking: vec!["Hm".to_owned()],
            text: vec!["Hi".to_owned(), " there".to_owned()],
            tools: vec![FakeToolUse {
                id: "t1".to_owned(),
                name: "f".to_owned(),
                input_pieces: vec!["{\"a\":".to_owned(), "1}".to_owned()],
            }],
            stop_reason: "tool_use".to_owned(),
            ..AnthropicConfig::default()
        };
        let plain = message(&config, &json!("m"));
        assert_eq!(plain["content"][1]["text"], "Hi there");
        assert_eq!(plain["content"][2]["input"], json!({"a": 1}));
        let text = stream(&config, &json!("m"));
        assert!(text.starts_with("event: message_start\ndata: "));
        assert!(text.contains("\"partial_json\":\"1}\""));
        assert!(text.ends_with("event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"));
        let events = pieces(&config, true, text.clone());
        assert_eq!(events.concat(), text.as_bytes());
        assert!(events.iter().all(|event| event.ends_with(b"\n\n")));
    }
}
