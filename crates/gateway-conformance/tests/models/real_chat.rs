//! Chats with the real model through the built Gateway (C-4.1, C-4.2,
//! C-4.4, C-4.5, S-4.3, S-4.18, S-6.13, S-6.15, S-6.21, S-8.1): plain
//! and streamed replies, thinking on and off, a tool call, keep-alives
//! while a long prompt is read, and a prompt too long for the context.
//! The model's wording is free: only the shape of its answers is checked.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::Discovery;
use gateway_conformance::events::EventStream;
use gateway_conformance::http::{RawResponse, send_post};
use serde_json::{Value, json};

use super::{CONTEXT, NAME, finish, server_logs, start};

/// How long one read of a reply may wait. The Gateway sends a keep-alive
/// at least every `keepalive_seconds`, so this is generous.
const READ: Duration = Duration::from_secs(120);

/// A chat to [`NAME`] saying `prompt`, with `fields` added.
fn chat(prompt: &str, fields: &Value) -> String {
    let mut body = json!({
        "model": NAME,
        "messages": [{"role": "user", "content": prompt}],
    });
    for (key, value) in fields.as_object().unwrap() {
        body[key] = value.clone();
    }
    body.to_string()
}

/// Sends a chat that is not streamed; its whole answer.
fn plain(found: &Discovery, body: &str) -> RawResponse {
    let mut connection =
        send_post(found.port, "/v1/chat/completions", &[&found.bearer()], body).unwrap();
    connection.set_read_timeout(READ).unwrap();
    connection.read_response().unwrap()
}

/// Opens a streamed chat with `body`.
fn open(found: &Discovery, body: &str) -> EventStream {
    EventStream::post(found.port, "/v1/chat/completions", &[&found.bearer()], body).unwrap()
}

/// Every block of `stream` until it ends.
fn blocks(stream: &mut EventStream) -> Vec<String> {
    let mut blocks = Vec::new();
    while let Some(block) = stream.next_block(READ).unwrap() {
        blocks.push(block);
    }
    blocks
}

/// The JSON of a `data:` block.
fn data(block: &str) -> Value {
    let json = block
        .strip_prefix("data: ")
        .unwrap_or_else(|| panic!("not a data block: {block:?}"));
    serde_json::from_str(json).unwrap()
}

/// The chunks of a stream's `data:` blocks, without `[DONE]`.
fn chunks(blocks: &[String]) -> Vec<Value> {
    blocks
        .iter()
        .filter(|block| block.starts_with("data: {"))
        .map(|block| data(block))
        .collect()
}

/// The pieces of `field` of the deltas in `chunks`, joined.
pub(super) fn joined(chunks: &[Value], field: &str) -> String {
    chunks
        .iter()
        .filter_map(|chunk| chunk["choices"][0]["delta"][field].as_str())
        .collect()
}

/// The finish reason the stream's chunks give.
fn finish_reason(chunks: &[Value]) -> Option<String> {
    chunks
        .iter()
        .find_map(|chunk| chunk["choices"][0]["finish_reason"].as_str())
        .map(str::to_owned)
}

/// [`whole_stream_of`] for [`NAME`].
fn whole_stream(blocks: &[String]) -> Vec<Value> {
    whole_stream_of(blocks, NAME)
}

/// Checks `blocks` is a whole stream of chunks (C-4.2): only `data:`
/// blocks and keep-alives, chunks of `model` with an index on every
/// choice, ending with `data: [DONE]`; its chunks.
pub(super) fn whole_stream_of(blocks: &[String], model: &str) -> Vec<Value> {
    assert_eq!(
        blocks.last().map(String::as_str),
        Some("data: [DONE]"),
        "{blocks:?}"
    );
    assert!(
        blocks
            .iter()
            .all(|block| block == ": keep-alive" || block.starts_with("data: ")),
        "{blocks:?}"
    );
    let chunks = chunks(blocks);
    assert!(!chunks.is_empty(), "{blocks:?}");
    for chunk in &chunks {
        assert!(chunk.get("error").is_none(), "{chunk}");
        assert_eq!(chunk["object"], "chat.completion.chunk", "{chunk}");
        assert_eq!(chunk["model"], model, "{chunk}");
        for choice in chunk["choices"].as_array().unwrap() {
            assert!(choice["index"].is_u64(), "{chunk}");
        }
    }
    chunks
}

/// Opens a streamed chat with `body` and checks its head; its blocks.
pub(super) fn streamed(found: &Discovery, body: &str) -> Vec<String> {
    let mut stream = open(found, body);
    let head = stream.head().clone();
    assert_eq!(head.status, 200, "{}", head.text());
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    blocks(&mut stream)
}

#[test]
fn c4_1_c4_2_s4_3_a_real_plain_chat_and_a_streamed_one_get_sensible_replies() {
    let Some(model) = start("real_plain_and_streamed", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    let prompt = "Say hello in a few words.";
    let no_thinking = json!({"chat_template_kwargs": {"enable_thinking": false}, "max_tokens": 64});
    // Not streamed: one completion.
    let mut fields = no_thinking.clone();
    fields["stream"] = json!(false);
    let answer = plain(found, &chat(prompt, &fields));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(
        answer
            .header("content-type")
            .is_some_and(|value| value.starts_with("application/json")),
        "{:?}",
        answer.headers
    );
    let completion = answer.json().unwrap();
    assert_eq!(completion["object"], "chat.completion", "{completion}");
    assert_eq!(completion["model"], NAME, "{completion}");
    let message = &completion["choices"][0]["message"];
    assert_eq!(message["role"], "assistant", "{completion}");
    let content = message["content"].as_str().unwrap_or_default();
    assert!(!content.trim().is_empty(), "{completion}");
    assert!(!content.contains("<think>"), "{completion}");
    assert!(
        completion["usage"]["completion_tokens"].is_u64(),
        "{completion}"
    );
    eprintln!("plain reply: {content:?}");
    // Streamed: chunks, then usage, then [DONE].
    let mut fields = no_thinking;
    fields["stream"] = json!(true);
    fields["stream_options"] = json!({"include_usage": true});
    let blocks = streamed(found, &chat(prompt, &fields));
    let chunks = whole_stream(&blocks);
    let content = joined(&chunks, "content");
    assert!(!content.trim().is_empty(), "{blocks:?}");
    assert!(
        matches!(finish_reason(&chunks).as_deref(), Some("stop" | "length")),
        "{blocks:?}"
    );
    let usage = chunks.last().unwrap();
    assert!(usage["usage"]["total_tokens"].is_u64(), "{usage}");
    eprintln!("streamed reply: {content:?}");
    finish(model);
}

#[test]
fn s6_13_s6_15_s6_21_real_thinking_switched_on_gives_reasoning_and_off_gives_none() {
    let Some(model) = start("real_thinking", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    assert_eq!(model.entry["thinking"], "switchable");
    let prompt = "What is 2 + 3? Answer with the number only.";
    // On, asked the OpenAI way (S-6.13): reasoning, then an answer.
    let on = json!({"reasoning_effort": "high", "stream": true, "max_tokens": 3000});
    let blocks = streamed(found, &chat(prompt, &on));
    let chunks = whole_stream(&blocks);
    let reasoning = joined(&chunks, "reasoning_content");
    let content = joined(&chunks, "content");
    assert!(!reasoning.trim().is_empty(), "no reasoning: {blocks:?}");
    assert!(!content.contains("<think>"), "{content:?}");
    assert_eq!(
        finish_reason(&chunks).as_deref(),
        Some("stop"),
        "{blocks:?}"
    );
    assert!(content.contains('5'), "{content:?}");
    eprintln!(
        "on: {} characters of reasoning, then {content:?}",
        reasoning.len()
    );
    // Off, asked through the template's own switch: no reasoning at all.
    for off in [
        json!({"chat_template_kwargs": {"enable_thinking": false}, "stream": true, "max_tokens": 200}),
        json!({"reasoning_effort": "none", "stream": true, "max_tokens": 200}),
    ] {
        let blocks = streamed(found, &chat(prompt, &off));
        let chunks = whole_stream(&blocks);
        assert_eq!(
            joined(&chunks, "reasoning_content"),
            "",
            "{off}: {blocks:?}"
        );
        let content = joined(&chunks, "content");
        assert!(!content.contains("<think>"), "{off}: {content:?}");
        assert!(content.contains('5'), "{off}: {content:?}");
        eprintln!("off ({off}): {content:?}");
    }
    finish(model);
}

#[test]
fn c4_1_c4_2_a_real_tool_call_comes_back_as_tool_calls() {
    let Some(model) = start("real_tool_call", CONTEXT, "") else {
        return;
    };
    let tools = json!([{
        "type": "function",
        "function": {
            "name": "get_weather",
            "description": "The current weather in a city.",
            "parameters": {
                "type": "object",
                "properties": {"city": {"type": "string", "description": "The city's name."}},
                "required": ["city"],
            },
        },
    }]);
    let body = json!({
        "model": NAME,
        "messages": [
            {"role": "system", "content": "You answer questions about the weather by calling the get_weather tool."},
            {"role": "user", "content": "What is the weather in Oslo right now?"},
        ],
        "tools": tools,
        "tool_choice": "auto",
        "temperature": 0,
        "stream": true,
        "chat_template_kwargs": {"enable_thinking": false},
        "max_tokens": 256,
    });
    let blocks = streamed(&model.found, &body.to_string());
    let chunks = whole_stream(&blocks);
    assert_eq!(
        finish_reason(&chunks).as_deref(),
        Some("tool_calls"),
        "{blocks:?}"
    );
    // The call's pieces, put together by their index.
    let mut name = String::new();
    let mut arguments = String::new();
    let mut id = String::new();
    for chunk in &chunks {
        let Some(calls) = chunk["choices"][0]["delta"]["tool_calls"].as_array() else {
            continue;
        };
        for call in calls {
            assert_eq!(call["index"], 0, "{chunk}");
            id.push_str(call["id"].as_str().unwrap_or_default());
            name.push_str(call["function"]["name"].as_str().unwrap_or_default());
            arguments.push_str(call["function"]["arguments"].as_str().unwrap_or_default());
        }
    }
    assert!(!id.is_empty(), "{blocks:?}");
    assert_eq!(name, "get_weather", "{blocks:?}");
    let arguments: Value = serde_json::from_str(&arguments).unwrap();
    let city = arguments["city"].as_str().unwrap_or_default();
    assert!(city.contains("Oslo"), "{arguments}");
    eprintln!("tool call {id}: {name}({arguments})");
    finish(model);
}

/// A long text of `lines` numbered lines, about a dozen tokens each.
fn long_text(lines: usize) -> String {
    let mut text = String::new();
    for line in 1..=lines {
        writeln!(
            text,
            "Note {line}: the river flows past the old mill at dawn."
        )
        .unwrap();
    }
    text
}

#[test]
fn s8_1_c4_5_a_long_real_prompt_gets_keep_alives_before_its_first_token() {
    let Some(model) = start(
        "real_long_prompt",
        CONTEXT,
        "[timeouts]\nkeepalive_seconds = 1\n",
    ) else {
        return;
    };
    let prompt = format!(
        "{}\nHow many notes are there above? Answer in one short sentence.",
        long_text(400)
    );
    let fields = json!({
        "stream": true,
        "stream_options": {"include_usage": true},
        "chat_template_kwargs": {"enable_thinking": false},
        "max_tokens": 64,
    });
    let sent = Instant::now();
    let mut stream = open(&model.found, &chat(&prompt, &fields));
    let head = stream.head().clone();
    assert_eq!(head.status, 200, "{}", head.text());
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    let headers_after = sent.elapsed();
    let blocks = blocks(&mut stream);
    // While the model server reads the prompt, only keep-alives come. The
    // real build sends its stream's headers at once, so these are S-8.1's
    // keep-alives in a silent stream; S-8.2's early stream is checked with
    // the fake model server (`early.rs`).
    let first_data = blocks
        .iter()
        .position(|block| block.starts_with("data: "))
        .unwrap_or_else(|| panic!("no reply: {blocks:?}"));
    let before = &blocks[..first_data];
    assert!(!before.is_empty(), "no keep-alive before the first token");
    assert!(
        before.iter().all(|block| block == ": keep-alive"),
        "{before:?}"
    );
    let chunks = whole_stream(&blocks);
    assert!(!joined(&chunks, "content").trim().is_empty(), "{blocks:?}");
    let prompt_tokens = chunks.last().unwrap()["usage"]["prompt_tokens"]
        .as_u64()
        .unwrap_or_default();
    assert!(
        (3000..u64::from(CONTEXT)).contains(&prompt_tokens),
        "{prompt_tokens} prompt tokens"
    );
    eprintln!(
        "{prompt_tokens} prompt tokens: headers after {headers_after:?}, {} keep-alives \
         before the first token, whole reply after {:?}: {:?}",
        before.len(),
        sent.elapsed(),
        joined(&chunks, "content")
    );
    finish(model);
}

#[test]
fn s4_18_c4_4_a_prompt_too_long_for_the_real_context_gets_the_model_servers_own_error() {
    let Some(model) = start("real_too_long", 2048, "") else {
        return;
    };
    let found = &model.found;
    let prompt = format!("{}\nSummarise the notes.", long_text(400));
    let no_thinking = json!({"chat_template_kwargs": {"enable_thinking": false}, "max_tokens": 16});
    for stream in [false, true] {
        let mut fields = no_thinking.clone();
        fields["stream"] = json!(stream);
        let body = chat(&prompt, &fields);
        // Streamed or not, it is refused before any stream (C-4.3).
        let mut opened = open(found, &body);
        let head = opened.head().clone();
        assert!(blocks(&mut opened).is_empty(), "stream {stream}");
        eprintln!("stream {stream}: {} {}", head.status, head.text());
        assert_eq!(head.status, 400, "stream {stream}: {}", head.text());
        assert_eq!(head.header("content-type"), Some("application/json"));
        let envelope = head.json().unwrap();
        let error = &envelope["error"];
        assert_eq!(error["type"], "invalid_request_error", "{envelope}");
        assert_eq!(error["code"], "upstream_client_error", "{envelope}");
        let message = error["message"].as_str().unwrap_or_default();
        assert!(
            message.contains("context"),
            "{envelope}\n{}",
            server_logs(&model.home)
        );
    }
    finish(model);
}
