//! `POST /v1/chat/completions` to a ready local model (C-4.1 to C-4.5,
//! S-4.3, S-5.13, S-5.16, S-6.13, S-6.15, S-8.1), checked from outside
//! with the fake llama-server.

use std::time::Duration;

use gateway_conformance::discovery::Discovery;
use gateway_conformance::events::EventStream;
use gateway_conformance::http::post;
use gateway_fakes::llama::{self, Control, Hold, Reply, Start};
use gateway_fakes::record::RequestRecord;
use serde_json::{Value, json};

use super::tests::{NAME, Setup, finish, launch, runs, setup, wait_for_list};

/// How long one read of a stream may wait.
const READ: Duration = Duration::from_secs(10);

/// A home with one ready model, [`NAME`], whose model server answers
/// chats with `reply`; `extra` is added to the settings.
pub(super) fn ready_model(
    test: &str,
    reply: Reply,
    extra: &str,
) -> (Setup, gateway_conformance::RunningGateway, Discovery) {
    let control = Control::every_start(Start {
        reply,
        ..Start::default()
    });
    let setup = setup(test, &control, &[(NAME, "")], extra);
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    (setup, gateway, found)
}

/// A streamed chat to [`NAME`] with `fields` added.
pub(super) fn chat(fields: &Value) -> String {
    let mut body = json!({
        "model": NAME,
        "messages": [{"role": "user", "content": "Say hello."}],
        "stream": true,
    });
    for (key, value) in fields.as_object().unwrap() {
        body[key] = value.clone();
    }
    body.to_string()
}

/// Opens a streamed chat with `body`.
pub(super) fn open(found: &Discovery, body: &str) -> EventStream {
    EventStream::post(found.port, "/v1/chat/completions", &[&found.bearer()], body).unwrap()
}

/// Every block of `stream` until it ends.
pub(super) fn blocks(stream: &mut EventStream) -> Vec<String> {
    let mut blocks = Vec::new();
    while let Some(block) = stream.next_block(READ).unwrap() {
        blocks.push(block);
    }
    blocks
}

/// The JSON of a `data:` block.
pub(super) fn data(block: &str) -> Value {
    let json = block
        .strip_prefix("data: ")
        .unwrap_or_else(|| panic!("not a data block: {block:?}"));
    serde_json::from_str(json).unwrap()
}

/// The chats the fake model server received.
pub(super) fn chats(setup: &Setup) -> Vec<RequestRecord> {
    llama::requests(&setup.state)
        .unwrap()
        .into_iter()
        .filter(|request| request.path() == "/v1/chat/completions")
        .collect()
}

/// The text pieces of the content (or, with `reasoning`, the reasoning)
/// in `blocks`.
fn joined(blocks: &[String], field: &str) -> String {
    blocks
        .iter()
        .filter(|block| block.starts_with("data: {"))
        .filter_map(|block| {
            data(block)["choices"][0]["delta"][field]
                .as_str()
                .map(str::to_owned)
        })
        .collect()
}

#[test]
fn c4_1_c4_2_s4_3_s5_13_s5_16_a_streamed_tool_round_goes_through_and_comes_back_unchanged() {
    // Old bug https://github.com/cppalliance/runvil-harness/issues/12 (the
    // default `parallel_tool_calls: true` below; D-116).
    let reply = Reply {
        content: "Hello there friend.".to_owned(),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("a_streamed_tool_round", reply, "");
    // The body the Harness client builds for a tool round (C-4.1), plus
    // fields the model server must not get (S-5.13).
    let body = r#"{"model":"qwen3:test","messages":[{"role":"system","content":"Be brief."},{"role":"user","content":"Weather?"},{"role":"assistant","content":null,"tool_calls":[{"id":"call_1","type":"function","function":{"name":"weather","arguments":"{\"city\":\"Oslo\"}"}}]},{"role":"tool","tool_call_id":"call_1","content":"Sunny"}],"stream":true,"stream_options":{"include_usage":true},"tools":[{"type":"function","function":{"name":"weather","description":"The weather.","parameters":{"type":"object","properties":{"zeta":{"type":"string"},"alpha":{"type":"string"}},"required":["zeta"]}}}],"tool_choice":"auto","temperature":0.2,"max_tokens":256,"chat_template_kwargs":{"enable_thinking":false},"user":"someone","n":1,"grammar":"root ::= x","made_up":true}"#;
    let mut stream = open(&found, body);
    let head = stream.head().clone();
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    assert_eq!(head.header("cache-control"), Some("no-cache"));
    assert_eq!(head.header("x-accel-buffering"), Some("no"));
    let blocks = blocks(&mut stream);
    // C-4.2: chunks with an index on every choice, then usage, then [DONE].
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    let chunks: Vec<Value> = blocks[..blocks.len() - 1]
        .iter()
        .map(|block| data(block))
        .collect();
    assert_eq!(chunks[0]["choices"][0]["delta"]["role"], "assistant");
    assert_eq!(joined(&blocks, "content"), "Hello there friend.");
    for chunk in &chunks {
        assert_eq!(chunk["object"], "chat.completion.chunk");
        assert_eq!(chunk["model"], NAME);
        for choice in chunk["choices"].as_array().unwrap() {
            assert!(choice["index"].is_u64(), "{chunk}");
        }
    }
    assert_eq!(
        chunks[chunks.len() - 2]["choices"][0]["finish_reason"],
        "stop"
    );
    let usage = &chunks[chunks.len() - 1];
    assert_eq!(usage["choices"], json!([]));
    assert!(usage["usage"]["total_tokens"].is_u64(), "{usage}");
    // What the model server got: the listed fields only, with the model
    // server's key, and the tool schema's keys in the caller's order.
    let received = chats(&setup);
    assert_eq!(received.len(), 1);
    let sent: Value = serde_json::from_str(body).unwrap();
    let mut expected = json!({"model": NAME});
    for key in [
        "messages",
        "stream",
        "stream_options",
        "tools",
        "tool_choice",
        "temperature",
        "max_tokens",
        "chat_template_kwargs",
    ] {
        expected[key] = sent[key].clone();
    }
    // With `tools` and nothing said, several calls are asked for (S-5.13,
    // DECISIONS.md D-116).
    expected["parallel_tool_calls"] = json!(true);
    assert_eq!(received[0].json().unwrap(), expected);
    let text = &received[0].body;
    assert!(
        text.find("\"zeta\"").unwrap() < text.find("\"alpha\"").unwrap(),
        "{text}"
    );
    let key = runs(&setup)[0].api_key.clone().unwrap();
    assert_eq!(
        received[0].header("authorization"),
        Some(format!("Bearer {key}").as_str())
    );
    assert!(!text.contains(&found.api_key));
    finish(setup, gateway);
}

#[test]
fn s5_13_a_chat_with_tools_asks_the_model_server_for_several_calls_unless_the_caller_says_no() {
    // Old bug https://github.com/cppalliance/runvil-harness/issues/12: a
    // local model never got several tool calls in one reply, because the
    // model server was never asked for them. S-5.13 (D-116): with `tools`,
    // the caller's `true` or `false`, else `true`; without `tools`, no such
    // field. (Keeping one call in the reply, S-7.21, is feature 17.)
    let (setup, gateway, found) = ready_model("asks_for_several_calls", Reply::default(), "");
    let tools = json!([{"type": "function", "function": {
        "name": "weather",
        "parameters": {"type": "object", "properties": {}},
    }}]);
    let cases = [
        (json!({"tools": tools}), Some(json!(true))),
        (
            json!({"tools": tools, "parallel_tool_calls": false}),
            Some(json!(false)),
        ),
        (
            json!({"tools": tools, "parallel_tool_calls": true}),
            Some(json!(true)),
        ),
        // Neither `true` nor `false`: several (S-5.13, "else `true`").
        (
            json!({"tools": tools, "parallel_tool_calls": null}),
            Some(json!(true)),
        ),
        (json!({}), None),
        (json!({"parallel_tool_calls": true}), None),
    ];
    for (index, (fields, expected)) in cases.iter().enumerate() {
        let blocks = blocks(&mut open(&found, &chat(fields)));
        assert_eq!(
            blocks.last().map(String::as_str),
            Some("data: [DONE]"),
            "{fields}"
        );
        let recorded = chats(&setup);
        assert_eq!(recorded.len(), index + 1, "{fields}");
        let received = recorded[index].json().unwrap();
        assert_eq!(
            received.get("parallel_tool_calls"),
            expected.as_ref(),
            "{fields}: {received}"
        );
    }
    finish(setup, gateway);
}

#[test]
fn s5_13_s9_2_an_entry_that_says_false_asks_for_one_call_unless_the_caller_says() {
    // D-141: when the caller says nothing, the entry's own
    // `parallel_tool_calls` is sent; the caller's own value still wins.
    let control = Control::every_start(Start::default());
    let setup = setup(
        "entry_parallel_false",
        &control,
        &[(
            NAME,
            "parallel_tool_calls = false
",
        )],
        "",
    );
    let (gateway, found) = launch(&setup);
    let list = wait_for_list(&found, &[NAME]);
    assert_eq!(list["data"][0]["parallel_tool_calls"], false, "{list}");
    let tools = json!([{"type": "function", "function": {
        "name": "weather",
        "parameters": {"type": "object", "properties": {}},
    }}]);
    let cases = [
        (json!({"tools": tools}), false),
        (json!({"tools": tools, "parallel_tool_calls": null}), false),
        (json!({"tools": tools, "parallel_tool_calls": true}), true),
        (json!({"tools": tools, "parallel_tool_calls": false}), false),
    ];
    for (index, (fields, expected)) in cases.iter().enumerate() {
        let blocks = blocks(&mut open(&found, &chat(fields)));
        assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
        let recorded = chats(&setup);
        assert_eq!(recorded.len(), index + 1, "{fields}");
        let received = recorded[index].json().unwrap();
        assert_eq!(
            received.get("parallel_tool_calls"),
            Some(&json!(expected)),
            "{fields}: {received}"
        );
    }
    finish(setup, gateway);
}

#[test]
fn c4_1_s4_3_a_plain_chat_gets_one_completion() {
    let (setup, gateway, found) = ready_model("a_plain_chat", Reply::default(), "");
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &chat(&json!({"stream": false})),
    )
    .unwrap();
    assert_eq!(answer.status, 200);
    // The model server's own type, passed on (S-4.2).
    assert!(
        answer
            .header("content-type")
            .is_some_and(|value| value.starts_with("application/json"))
    );
    assert!(answer.header("content-length").is_some());
    let completion = answer.json().unwrap();
    assert_eq!(completion["object"], "chat.completion");
    assert_eq!(
        completion["choices"][0]["message"]["content"],
        Reply::default().content
    );
    finish(setup, gateway);
}

#[test]
fn s6_13_s6_15_thinking_is_switched_on_and_off_for_the_models_template() {
    let reply = Reply {
        content: "Done.".to_owned(),
        reasoning: Some("Let me think.".to_owned()),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("thinking_is_switched", reply, "");
    // The fake's template is "on/off only", as Qwen3's is (S-6.14).
    let cases = [
        (
            json!({"chat_template_kwargs": {"enable_thinking": false}}),
            json!({"enable_thinking": false}),
            "",
        ),
        (
            json!({"thinking": {"type": "enabled"}}),
            json!({"enable_thinking": true}),
            "Let me think.",
        ),
        (
            json!({"reasoning_effort": "none", "chat_template_kwargs": {"keep": 1}}),
            json!({"keep": 1, "enable_thinking": false}),
            "",
        ),
        (
            json!({"reasoning_effort": "high"}),
            json!({"enable_thinking": true}),
            "Let me think.",
        ),
    ];
    for (index, (fields, kwargs, reasoning)) in cases.iter().enumerate() {
        let blocks = blocks(&mut open(&found, &chat(fields)));
        assert_eq!(joined(&blocks, "reasoning_content"), *reasoning, "{fields}");
        assert_eq!(joined(&blocks, "content"), "Done.", "{fields}");
        let received = chats(&setup)[index].json().unwrap();
        assert_eq!(received["chat_template_kwargs"], *kwargs, "{fields}");
        assert!(received.get("reasoning_effort").is_none(), "{received}");
        assert!(received.get("thinking").is_none(), "{received}");
    }
    finish(setup, gateway);
}

#[test]
fn s8_1_c4_5_keep_alives_while_the_model_server_is_silent_between_events() {
    let reply = Reply {
        hold: Some(Hold::AfterChunks(2)),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model(
        "keep_alives_while_silent",
        reply,
        "[timeouts]\nkeepalive_seconds = 1\n",
    );
    let mut stream = open(&found, &chat(&json!({})));
    assert!(
        stream
            .next_block(READ)
            .unwrap()
            .unwrap()
            .starts_with("data: {")
    );
    assert!(
        stream
            .next_block(READ)
            .unwrap()
            .unwrap()
            .starts_with("data: {")
    );
    // The fake is now silent until released: whatever comes before the
    // release is the Gateway's, and it is keep-alives.
    for _ in 0..2 {
        assert_eq!(
            stream.next_block(READ).unwrap().as_deref(),
            Some(": keep-alive")
        );
    }
    llama::release(&setup.state).unwrap();
    let rest = blocks(&mut stream);
    assert_eq!(rest.last().map(String::as_str), Some("data: [DONE]"));
    assert!(
        rest.iter()
            .all(|block| block == ": keep-alive" || block.starts_with("data: ")),
        "{rest:?}"
    );
    finish(setup, gateway);
}

#[test]
fn s8_1_a_keep_alive_comes_before_the_first_event_too() {
    let reply = Reply {
        hold: Some(Hold::AfterChunks(0)),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model(
        "a_keep_alive_before_the_first",
        reply,
        "[timeouts]\nkeepalive_seconds = 1\n",
    );
    let mut stream = open(&found, &chat(&json!({})));
    assert_eq!(stream.head().status, 200);
    assert_eq!(
        stream.next_block(READ).unwrap().as_deref(),
        Some(": keep-alive")
    );
    llama::release(&setup.state).unwrap();
    let rest = blocks(&mut stream);
    assert_eq!(rest.last().map(String::as_str), Some("data: [DONE]"));
    finish(setup, gateway);
}
