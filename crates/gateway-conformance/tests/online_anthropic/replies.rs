//! Anthropic's answers translated back: the plain reply, the stream, its
//! ending and its error event.

use serde_json::{Value, json};

use gateway_fakes::provider::AnthropicConfig;

use super::setup::{Setup, data, rich};

#[test]
fn s16_16_c4_2_a_plain_reply_is_translated() {
    let config = AnthropicConfig {
        piece_bytes: 7,
        pause_ms: 2,
        ..rich()
    };
    let setup = Setup::keyed("s16_16_plain_reply", &config, "");
    let answer = setup.chat(
        &[&setup.found.bearer()],
        &json!({"model": "claude/chat", "messages": [{"role": "user", "content": "hi"}]}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(
        answer
            .header("content-type")
            .unwrap()
            .starts_with("application/json")
    );
    assert!(answer.header("request-id").is_none());
    let reply = answer.json().unwrap();
    assert!(reply["created"].is_u64());
    assert_eq!(reply["id"], "msg_rich");
    assert_eq!(reply["object"], "chat.completion");
    assert_eq!(reply["model"], "claude/chat");
    let choice = &reply["choices"][0];
    assert_eq!(choice["index"], 0);
    assert_eq!(choice["finish_reason"], "tool_calls");
    let message = &choice["message"];
    assert_eq!(message["role"], "assistant");
    assert_eq!(message["content"], "Hé😀 there");
    assert_eq!(message["reasoning_content"], "Let me think.");
    let call = &message["tool_calls"][0];
    assert_eq!(call["id"], "toolu_1");
    assert_eq!(call["type"], "function");
    assert_eq!(call["function"]["name"], "get_weather");
    let arguments: Value =
        serde_json::from_str(call["function"]["arguments"].as_str().unwrap()).unwrap();
    assert_eq!(arguments, json!({"city": "Paris"}));
    assert_eq!(
        reply["usage"],
        json!({"prompt_tokens": 12, "completion_tokens": 34, "total_tokens": 46})
    );
    setup.finish();
}

#[test]
fn s16_17_s16_23_s8_9_c4_2_a_stream_is_translated() {
    // One byte at a time, lines ending in `\r\n`: characters and lines
    // split across pieces arrive whole.
    let config = AnthropicConfig {
        piece_bytes: 1,
        crlf: true,
        ..rich()
    };
    let setup = Setup::keyed("s16_17_stream", &config, "");
    let body = json!({"model": "claude/chat", "stream": true,
        "stream_options": {"include_usage": true},
        "messages": [{"role": "user", "content": "hi"}]});
    let (head, blocks) = setup.stream(&body);
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    assert_eq!(head.header("cache-control"), Some("no-cache"));
    assert_eq!(head.header("x-accel-buffering"), Some("no"));
    assert!(head.header("request-id").is_none());
    assert_eq!(setup.sent()[0].json().unwrap()["stream"], true);
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    let chunks: Vec<Value> = blocks[..blocks.len() - 1].iter().map(|b| data(b)).collect();
    let (mut text, mut thinking, mut arguments) = (String::new(), String::new(), String::new());
    let mut finish = Vec::new();
    for chunk in &chunks {
        assert_eq!(chunk["object"], "chat.completion.chunk");
        assert_eq!(chunk["model"], "claude/chat");
        assert_eq!(chunk["id"], "msg_rich");
        let Some(choice) = chunk["choices"].as_array().unwrap().first() else {
            continue;
        };
        assert_eq!(choice["index"], 0);
        let delta = &choice["delta"];
        text.push_str(delta["content"].as_str().unwrap_or_default());
        thinking.push_str(delta["reasoning_content"].as_str().unwrap_or_default());
        if let Some(call) = delta["tool_calls"].get(0) {
            assert_eq!(call["index"], 0);
            arguments.push_str(call["function"]["arguments"].as_str().unwrap());
            if call.get("id").is_some() {
                assert_eq!(call["id"], "toolu_1");
                assert_eq!(call["function"]["name"], "get_weather");
            }
        }
        if !choice["finish_reason"].is_null() {
            finish.push(choice["finish_reason"].clone());
        }
    }
    assert_eq!(chunks[0]["choices"][0]["delta"]["role"], "assistant");
    assert_eq!(text, "Hé😀 there");
    assert_eq!(thinking, "Let me think.");
    let arguments: Value = serde_json::from_str(&arguments).unwrap();
    assert_eq!(arguments, json!({"city": "Paris"}));
    assert_eq!(finish, vec![json!("tool_calls")]);
    let usage = chunks.last().unwrap();
    assert_eq!(usage["choices"], json!([]));
    assert_eq!(
        usage["usage"],
        json!({"prompt_tokens": 12, "completion_tokens": 34, "total_tokens": 46})
    );
    assert!(blocks.iter().all(|block| !block.contains("event:")));
    setup.finish();
}

#[test]
fn s16_17_a_stream_without_message_stop_still_ends_well() {
    let config = AnthropicConfig {
        no_message_stop: true,
        ..AnthropicConfig::default()
    };
    let setup = Setup::keyed("s16_17_no_message_stop", &config, "");
    let body = json!({"model": "claude/chat", "stream": true, "messages": []});
    let (_, blocks) = setup.stream(&body);
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    let ending = data(&blocks[blocks.len() - 2]);
    assert_eq!(ending["choices"][0]["finish_reason"], "stop");
    assert!(blocks.iter().all(|block| !block.contains("\"error\"")));
    // No usage chunk unless asked.
    assert!(blocks.iter().all(|block| !block.contains("\"usage\"")));
    setup.finish();
}

#[test]
fn s16_22_c4_3_an_error_event_ends_the_stream() {
    let config = AnthropicConfig {
        error: Some(json!({"type": "overloaded_error", "message": "Overloaded"})),
        ..AnthropicConfig::default()
    };
    let setup = Setup::keyed("s16_22_error_event", &config, "");
    let body = json!({"model": "claude/chat", "stream": true, "messages": []});
    let (head, blocks) = setup.stream(&body);
    assert_eq!(head.status, 200);
    assert_eq!(
        data(blocks.last().unwrap()),
        json!({"error": {"message": "Overloaded", "type": "server_error",
            "code": "upstream_error"}})
    );
    assert!(blocks.iter().all(|block| block != "data: [DONE]"));
    setup.finish();
}
