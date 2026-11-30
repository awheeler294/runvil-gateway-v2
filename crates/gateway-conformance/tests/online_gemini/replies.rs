//! Google's answers translated back: the plain reply, the stream, its
//! ending and an error inside it.

use gateway_fakes::provider::GeminiConfig;
use serde_json::{Value, json};

use super::setup::{Setup, data, hi, rich, streamed};

#[test]
fn s16_19_c4_2_a_plain_reply_is_translated() {
    let config = GeminiConfig {
        piece_bytes: 7,
        pause_ms: 2,
        ..rich()
    };
    let setup = Setup::keyed("s16_19_plain_reply", &config, "");
    let answer = setup.chat(&[&setup.found.bearer()], &hi());
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(
        answer
            .header("content-type")
            .unwrap()
            .starts_with("application/json")
    );
    let reply = answer.json().unwrap();
    let created = reply["created"].as_u64().unwrap();
    assert_eq!(reply["id"], format!("chatcmpl-gemini-{created}"));
    assert_eq!(reply["object"], "chat.completion");
    assert_eq!(reply["model"], "google/chat");
    let choice = &reply["choices"][0];
    assert_eq!(choice["index"], 0);
    assert_eq!(choice["finish_reason"], "tool_calls");
    let message = &choice["message"];
    assert_eq!(message["role"], "assistant");
    assert_eq!(message["content"], "Hé😀 there");
    assert_eq!(message["reasoning_content"], "Let me think.");
    let calls = message["tool_calls"].as_array().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["id"], "call_0");
    assert_eq!(calls[0]["type"], "function");
    assert_eq!(calls[0]["function"]["name"], "get_weather");
    let arguments: Value =
        serde_json::from_str(calls[0]["function"]["arguments"].as_str().unwrap()).unwrap();
    assert_eq!(arguments, json!({"city": "Paris"}));
    assert_eq!(calls[1]["id"], "call_1");
    assert_eq!(
        reply["usage"],
        json!({"prompt_tokens": 12, "completion_tokens": 34, "total_tokens": 46})
    );
    setup.finish();
}

#[test]
fn s16_20_s16_23_s8_9_c4_2_a_stream_is_translated() {
    // One byte at a time, lines ending in `\r\n`: characters and lines
    // split across pieces arrive whole.
    let config = GeminiConfig {
        piece_bytes: 1,
        crlf: true,
        ..rich()
    };
    let setup = Setup::keyed("s16_20_stream", &config, "");
    let mut body = streamed();
    body["stream_options"] = json!({"include_usage": true});
    let (head, blocks) = setup.stream(&body);
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    assert_eq!(head.header("cache-control"), Some("no-cache"));
    assert_eq!(head.header("x-accel-buffering"), Some("no"));
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    let chunks: Vec<Value> = blocks[..blocks.len() - 1].iter().map(|b| data(b)).collect();
    let (mut text, mut thinking, mut calls, mut finish) =
        (String::new(), String::new(), Vec::new(), Vec::new());
    for chunk in &chunks {
        assert_eq!(chunk["object"], "chat.completion.chunk");
        assert_eq!(chunk["model"], "google/chat");
        assert_eq!(chunk["id"], chunks[0]["id"]);
        let Some(choice) = chunk["choices"].as_array().unwrap().first() else {
            continue;
        };
        assert_eq!(choice["index"], 0);
        let delta = &choice["delta"];
        text.push_str(delta["content"].as_str().unwrap_or_default());
        thinking.push_str(delta["reasoning_content"].as_str().unwrap_or_default());
        if let Some(call) = delta["tool_calls"].get(0) {
            calls.push(call.clone());
        }
        if !choice["finish_reason"].is_null() {
            finish.push(choice["finish_reason"].clone());
        }
    }
    assert!(
        chunks[0]["id"]
            .as_str()
            .unwrap()
            .starts_with("chatcmpl-gemini-")
    );
    assert_eq!(chunks[0]["choices"][0]["delta"]["role"], "assistant");
    assert_eq!(text, "Hé😀 there");
    assert_eq!(thinking, "Let me think.");
    assert_eq!(
        calls,
        [
            json!({"index": 0, "id": "call_0", "type": "function",
                "function": {"name": "get_weather", "arguments": "{\"city\":\"Paris\"}"}}),
            json!({"index": 1, "id": "call_1", "type": "function",
                "function": {"name": "get_time", "arguments": "{}"}}),
        ]
    );
    assert_eq!(finish, vec![json!("tool_calls")]);
    let usage = chunks.last().unwrap();
    assert_eq!(usage["choices"], json!([]));
    assert_eq!(
        usage["usage"],
        json!({"prompt_tokens": 12, "completion_tokens": 34, "total_tokens": 46})
    );
    setup.finish();
}

#[test]
fn s16_20_the_kept_finish_reason_and_no_usage_unless_asked() {
    let config = GeminiConfig {
        finish_reason: "MAX_TOKENS".to_owned(),
        ..GeminiConfig::default()
    };
    let setup = Setup::keyed("s16_20_finish_reason", &config, "");
    let (_, blocks) = setup.stream(&streamed());
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    let ending = data(&blocks[blocks.len() - 2]);
    assert_eq!(ending["choices"][0]["finish_reason"], "length");
    assert!(blocks.iter().all(|block| !block.contains("\"usage\"")));
    setup.finish();
}

#[test]
fn s16_22_c4_3_an_error_inside_the_stream_ends_it() {
    let config = GeminiConfig {
        error: Some(json!({"code": 503, "message": "The model is overloaded.",
            "status": "UNAVAILABLE"})),
        ..GeminiConfig::default()
    };
    let setup = Setup::keyed("s16_22_google_error", &config, "");
    let (head, blocks) = setup.stream(&streamed());
    assert_eq!(head.status, 200);
    assert_eq!(
        data(blocks.last().unwrap()),
        json!({"error": {"message": "The model is overloaded.", "type": "server_error",
            "code": "upstream_error"}})
    );
    assert!(blocks.iter().all(|block| block != "data: [DONE]"));
    setup.finish();
}
