//! Canned chat replies, plain and streamed, with the behaviours a test can
//! choose (hold, crash, error part-way, slow chunks).

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::{Body, Bytes};
use axum::response::Response;
use serde_json::{Value, json};

use super::CRASH_CODE;
use super::control::{Hold, Reply, StreamError, ToolCallReply};
use super::server::Shared;
use crate::http::{Received, answer, json};

/// What the reply is made of, for one request.
#[derive(Debug)]
struct Plan {
    /// Each event in order, as sent, with the pause before it.
    events: Vec<(Duration, String)>,
    hold_after: Option<usize>,
    crash_after: Option<usize>,
    stream_error: Option<StreamError>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// A new reply id.
fn reply_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("chatcmpl-fake-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Answers `POST /v1/chat/completions`.
pub(super) async fn answer_chat(shared: &Arc<Shared>, received: &Received) -> Response {
    let Ok(request) = serde_json::from_slice::<Value>(&received.body) else {
        return json(
            400,
            &json!({"error": {"code": 400, "message": "the request body is not JSON", "type": "invalid_request_error"}}),
        );
    };
    let reply = &shared.setup.start.reply;
    let stream = request["stream"].as_bool() == Some(true);
    let pieced = !stream && reply.plain_piece_bytes.is_some();
    if reply.hold == Some(Hold::BeforeHeaders) || (!stream && !pieced && reply.hold.is_some()) {
        shared.wait_for_release().await;
    }
    if !stream && reply.crash_after_chunks.is_some() {
        shared.crash(CRASH_CODE).await;
    }
    if let Some(error) = &reply.error {
        return json(error.status, &json!({"error": error.error}));
    }
    let thinking = request
        .pointer("/chat_template_kwargs/enable_thinking")
        .and_then(Value::as_bool)
        != Some(false);
    let reasoning = reply.reasoning.as_deref().filter(|_| thinking);
    let model = shared.setup.args.model_name();
    let prompt_tokens = u64::try_from(request["messages"].to_string().len() / 4).unwrap_or(0);
    let completion_tokens = u64::try_from(reply.content.split_whitespace().count()).unwrap_or(0);
    shared.counts.add(prompt_tokens, completion_tokens);
    let usage = json!({
        "prompt_tokens": prompt_tokens,
        "completion_tokens": completion_tokens,
        "total_tokens": prompt_tokens + completion_tokens,
    });
    if !stream {
        let mut message = json!({"role": "assistant", "content": reply.content});
        if let Some(reasoning) = reasoning {
            message["reasoning_content"] = json!(reasoning);
        }
        if !reply.tool_calls.is_empty() {
            let calls: Vec<Value> = reply
                .tool_calls
                .iter()
                .map(|call| {
                    json!({"id": call.id, "type": "function",
                        "function": {"name": call.name, "arguments": call.arguments}})
                })
                .collect();
            message["tool_calls"] = json!(calls);
        }
        let completion = json!({
            "id": reply_id(),
            "object": "chat.completion",
            "created": now(),
            "model": model,
            "system_fingerprint": "b1-fake",
            "choices": [{"index": 0, "message": message, "finish_reason": finish_reason(&reply.tool_calls)}],
            "usage": usage,
        });
        return plain_answer(shared, &completion);
    }
    let include_usage = request
        .pointer("/stream_options/include_usage")
        .and_then(Value::as_bool)
        == Some(true);
    let mut events = stream_events(
        &model,
        reasoning,
        &reply.content,
        &reply.tool_calls,
        include_usage.then_some(&usage),
    );
    if reply.end_without_done {
        events.pop();
    }
    let plan = Arc::new(Plan {
        events: planned(reply, events),
        hold_after: match reply.hold {
            Some(Hold::AfterChunks(count)) => Some(count),
            _ => None,
        },
        crash_after: reply.crash_after_chunks,
        stream_error: reply.stream_error.clone(),
    });
    answer(
        200,
        &[
            ("content-type", "text/event-stream"),
            ("cache-control", "no-cache"),
        ],
        stream_body(Arc::clone(shared), plan),
    )
}

/// The data of each event of a streamed reply, in order.
fn stream_events(
    model: &str,
    reasoning: Option<&str>,
    content: &str,
    tool_calls: &[ToolCallReply],
    usage: Option<&Value>,
) -> Vec<String> {
    let id = reply_id();
    let created = now();
    let chunk = |delta: Value, finish: Value| {
        json!({
            "id": id,
            "object": "chat.completion.chunk",
            "created": created,
            "model": model,
            "system_fingerprint": "b1-fake",
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}],
        })
        .to_string()
    };
    let mut events = vec![chunk(
        json!({"role": "assistant", "content": null}),
        Value::Null,
    )];
    for word in reasoning.unwrap_or_default().split_inclusive(' ') {
        events.push(chunk(json!({"reasoning_content": word}), Value::Null));
    }
    for word in content.split_inclusive(' ') {
        events.push(chunk(json!({"content": word}), Value::Null));
    }
    for (index, call) in tool_calls.iter().enumerate() {
        events.push(chunk(
            json!({"tool_calls": [{"index": index, "id": call.id, "type": "function",
                "function": {"name": call.name, "arguments": ""}}]}),
            Value::Null,
        ));
        let half = call.arguments.len() / 2;
        let half = (half..=call.arguments.len())
            .find(|at| call.arguments.is_char_boundary(*at))
            .unwrap_or(call.arguments.len());
        let (first, second) = call.arguments.split_at(half);
        for piece in [first, second] {
            events.push(chunk(
                json!({"tool_calls": [{"index": index, "function": {"arguments": piece}}]}),
                Value::Null,
            ));
        }
    }
    events.push(chunk(json!({}), json!(finish_reason(tool_calls))));
    if let Some(usage) = usage {
        events.push(
            json!({
                "id": id, "object": "chat.completion.chunk", "created": created,
                "model": model, "choices": [], "usage": usage,
            })
            .to_string(),
        );
    }
    events.push("[DONE]".to_owned());
    events
}

/// Each event to send, with the pause before it: `reply`'s lead-in events,
/// then the events whose data is `events`.
fn planned(reply: &Reply, events: Vec<String>) -> Vec<(Duration, String)> {
    let lead_pause = Duration::from_millis(reply.lead_in_delay_ms);
    let chunk_pause = Duration::from_millis(reply.chunk_delay_ms);
    let mut planned: Vec<(Duration, String)> = reply
        .lead_in
        .iter()
        .map(|event| (lead_pause, format!("{event}\n\n")))
        .collect();
    for (index, data) in events.into_iter().enumerate() {
        let pause = match index {
            0 if planned.is_empty() => Duration::ZERO,
            0 => lead_pause,
            _ => chunk_pause,
        };
        planned.push((pause, format!("data: {data}\n\n")));
    }
    planned
}

/// `tool_calls` when the reply has tool calls, else `stop`.
fn finish_reason(tool_calls: &[ToolCallReply]) -> &'static str {
    if tool_calls.is_empty() {
        "stop"
    } else {
        "tool_calls"
    }
}

/// The streamed body: each event in turn (lead-in events first), with the
/// plan's holds, crash, error and pauses.
fn stream_body(shared: Arc<Shared>, plan: Arc<Plan>) -> Body {
    let stream = futures_util::stream::unfold(Some(0usize), move |sent| {
        let shared = Arc::clone(&shared);
        let plan = Arc::clone(&plan);
        async move {
            let sent = sent?;
            if plan.crash_after == Some(sent) {
                shared.crash(CRASH_CODE).await;
            }
            if plan.hold_after == Some(sent) {
                shared.wait_for_release().await;
            }
            if let Some(error) = plan
                .stream_error
                .as_ref()
                .filter(|error| error.after_chunks == sent)
            {
                let event = format!("data: {}\n\n", json!({"error": error.error}));
                return Some((Ok::<Bytes, Infallible>(Bytes::from(event)), None));
            }
            let (pause, event) = plan.events.get(sent)?;
            if !pause.is_zero() {
                tokio::time::sleep(*pause).await;
            }
            Some((Ok(Bytes::from(event.clone())), Some(sent + 1)))
        }
    });
    Body::from_stream(stream)
}

/// The plain reply `completion`: whole, or, with `plain_piece_bytes`, in
/// pieces of that many bytes (at least one) with its whole length in
/// `Content-Length`, a pause of `chunk_delay_ms` before each piece after
/// the first, and with `hold` `after_chunks`, a hold until release after
/// that many pieces (0: after the headers).
fn plain_answer(shared: &Arc<Shared>, completion: &Value) -> Response {
    let reply = &shared.setup.start.reply;
    let Some(size) = reply.plain_piece_bytes else {
        return json(200, completion);
    };
    let hold_after = match reply.hold {
        Some(Hold::AfterChunks(count)) => Some(count),
        _ => None,
    };
    let delay = Duration::from_millis(reply.chunk_delay_ms);
    let shared = Arc::clone(shared);
    let text = completion.to_string();
    let length = text.len().to_string();
    let pieces: Vec<Bytes> = text
        .into_bytes()
        .chunks(size.max(1))
        .map(Bytes::copy_from_slice)
        .collect();
    let stream = futures_util::stream::unfold(0usize, move |sent| {
        let shared = Arc::clone(&shared);
        let piece = pieces.get(sent).cloned();
        async move {
            if hold_after == Some(sent) {
                shared.wait_for_release().await;
            }
            let piece = piece?;
            if sent > 0 && !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            Some((Ok::<Bytes, Infallible>(piece), sent + 1))
        }
    });
    answer(
        200,
        &[
            ("content-type", "application/json; charset=utf-8"),
            ("content-length", &length),
        ],
        Body::from_stream(stream),
    )
}
