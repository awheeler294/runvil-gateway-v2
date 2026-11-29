//! Old-style completions from outside (S-4.4, S-4.2, S-8.2, S-8.5, S-8.6,
//! S-8.7): the checks made before anything is loaded, the default reply
//! length, `cmpl-` ids and the usage left out of streams. The fake
//! llama-server's `/v1/completions` writes `chatcmpl-` ids, as llama-server
//! does, and ends each stream with a last chunk carrying `usage` and a
//! usage chunk with no choices.

use gateway_fakes::llama::{Control, Hold, Reply, Start};
use serde_json::{Value, json};

use super::setup::{Setup, error};

const NAME: &str = "tiny";
const ROUTE: &str = "/v1/completions";

fn with_reply(reply: Reply) -> Control {
    Control::every_start(Start {
        reply,
        ..Start::default()
    })
}

/// The JSON data of each `data:` event of `text`, `[DONE]` as a string.
fn data_events(text: &str) -> Vec<Value> {
    text.split("\n\n")
        .filter_map(|event| {
            event
                .lines()
                .find_map(|line| line.strip_prefix("data: "))
                .map(|data| serde_json::from_str(data).unwrap_or_else(|_| json!(data)))
        })
        .collect()
}

#[test]
fn s4_4_a_completion_is_passed_on_with_old_style_ids_and_a_default_length() {
    let setup = Setup::new(
        "s4_4_a_completion_is_passed_on_with_old_style_ids_and_a_default_length",
        &Control::default(),
        &[NAME],
        "",
    );
    // Keyless from this computer (S-3.2); the Gateway's own fields go.
    let body = json!({"prompt": "Once upon", "conversation_id": "c", "n": 2});
    let answer = setup.post_whole(ROUTE, &body.to_string(), false);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let reply = answer.json().unwrap();
    assert!(
        reply["id"].as_str().unwrap().starts_with("cmpl-"),
        "{reply}"
    );
    assert!(!answer.text().contains("chatcmpl-"));
    assert_eq!(reply["object"], "text_completion");
    let sent = setup.received(ROUTE);
    assert_eq!(sent.len(), 1);
    // `max_tokens` is the context the model runs with (the fake's 4096),
    // added last; `n` goes as sent.
    assert_eq!(
        sent[0].json().unwrap(),
        json!({"prompt": "Once upon", "n": 2, "model": NAME, "max_tokens": 4096})
    );
    // A given length is sent unchanged, `null` replaced where it was.
    let body = json!({"max_tokens": 0, "prompt": ["a"]});
    assert_eq!(setup.post_whole(ROUTE, &body.to_string(), true).status, 200);
    let body = json!({"max_tokens": null, "prompt": {"prompt_string": "a"}});
    assert_eq!(setup.post_whole(ROUTE, &body.to_string(), true).status, 200);
    let sent = setup.received(ROUTE);
    assert_eq!(sent[1].json().unwrap()["max_tokens"], 0);
    assert_eq!(
        sent[2].json().unwrap(),
        json!({"max_tokens": 4096, "prompt": {"prompt_string": "a"}, "model": NAME})
    );
    setup.finish();
}

#[test]
fn s4_4_a_streamed_completion_loses_its_usage_unless_asked() {
    let setup = Setup::new(
        "s4_4_a_streamed_completion_loses_its_usage_unless_asked",
        &with_reply(Reply {
            content: "One two".to_owned(),
            ..Reply::default()
        }),
        &[NAME],
        "",
    );
    let answer = setup.post_whole(
        ROUTE,
        &json!({"prompt": "Hi", "stream": true}).to_string(),
        true,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(
        answer
            .header("content-type")
            .unwrap()
            .starts_with("text/event-stream")
    );
    let events = data_events(&answer.text());
    assert_eq!(events.last().unwrap(), &json!("[DONE]"));
    let chunks = &events[..events.len() - 1];
    assert!(!chunks.is_empty());
    for chunk in chunks {
        assert!(chunk.get("usage").is_none(), "{chunk}");
        assert!(!chunk["choices"].as_array().unwrap().is_empty(), "{chunk}");
        assert!(
            chunk["id"].as_str().unwrap().starts_with("cmpl-"),
            "{chunk}"
        );
    }
    let text: String = chunks
        .iter()
        .filter_map(|chunk| chunk["choices"][0]["text"].as_str())
        .collect();
    assert_eq!(text, "One two");
    // Asked for: the usage stays, only the ids change.
    let asked = json!({"prompt": "Hi", "stream": true, "stream_options": {"include_usage": true}});
    let answer = setup.post_whole(ROUTE, &asked.to_string(), true);
    let events = data_events(&answer.text());
    assert!(answer.text().contains("\"id\":\"cmpl-"));
    assert!(!answer.text().contains("chatcmpl-"));
    let last = &events[events.len() - 2];
    assert_eq!(last["choices"], json!([]));
    assert!(last["usage"]["total_tokens"].is_u64(), "{last}");
    setup.finish();
}

#[test]
#[rustfmt::skip]
fn s4_4_broken_completions_are_refused_before_anything_is_sent() {
    let setup = Setup::new(
        "s4_4_broken_completions_are_refused_before_anything_is_sent",
        &Control::default(),
        &[NAME],
        "",
    );
    let (bad, required) = ("malformed_request", "'prompt' is required for completions.");
    let kind = "'prompt' must be a string, an array or a {\"prompt_string\": ...} object.";
    let (unsupported, integer) = ("unsupported_parameter", "'max_tokens' must be an integer.");
    let cases = [
        (json!({}), bad, required),
        (json!({"prompt": null}), bad, required),
        (json!({"prompt": ""}), bad, required),
        (json!({"prompt": []}), bad, required),
        (json!({"prompt": 5}), bad, kind),
        (json!({"prompt": {"text": "a"}}), bad, kind),
        (json!({"prompt": "a", "echo": true}), unsupported, "echo is not supported for completions."),
        (json!({"prompt": "a", "echo": "x"}), unsupported, "echo is not supported for completions."),
        (json!({"prompt": "a", "suffix": "end"}), unsupported, "suffix is not supported for completions."),
        (json!({"prompt": "a", "best_of": 2}), unsupported, "best_of is not supported for completions."),
        (json!({"prompt": "a", "max_tokens": -1}), bad, "'max_tokens' must be at least 0."),
        (json!({"prompt": "a", "max_tokens": "5"}), bad, integer),
        (json!({"prompt": "a", "max_tokens": 1.5}), bad, integer),
        (json!({"prompt": "a", "max_tokens": true}), bad, integer),
        // The first problem is the answer.
        (json!({"prompt": 5, "echo": true}), bad, kind),
        (json!({"prompt": "a", "echo": 1, "max_tokens": -1}), unsupported, "echo is not supported for completions."),
    ];
    for (body, code, message) in cases {
        let answer = setup.post_whole(ROUTE, &body.to_string(), true);
        assert_eq!(
            error(&answer),
            (400, code.to_owned(), message.to_owned()),
            "{body}"
        );
    }
    // Accepted: options set to nothing, and `best_of` matching the answers.
    for body in [
        json!({"prompt": "a", "echo": false, "suffix": "", "best_of": 1}),
        json!({"prompt": "a", "echo": 0, "suffix": null, "best_of": 3, "n": 3}),
        json!({"prompt": "a", "best_of": 2, "n": 5, "n_cmpl": 2}),
    ] {
        let answer = setup.post_whole(ROUTE, &body.to_string(), true);
        assert_eq!(answer.status, 200, "{body}: {}", answer.text());
    }
    assert_eq!(setup.received(ROUTE).len(), 3);
    setup.finish();
}

#[test]
fn s4_4_s8_2_s8_5_a_late_completion_gets_its_early_stream_and_time_limit() {
    let setup = Setup::new(
        "s4_4_s8_2_s8_5_a_late_completion_gets_its_early_stream_and_time_limit",
        &with_reply(Reply {
            hold: Some(Hold::BeforeHeaders),
            ..Reply::default()
        }),
        &[NAME],
        "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 2\n",
    );
    let answer = setup.post_whole(
        ROUTE,
        &json!({"prompt": "Hi", "stream": true}).to_string(),
        true,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let text = answer.text();
    assert!(text.starts_with(": keep-alive\n\n"), "{text}");
    let events = data_events(&text);
    assert_eq!(events[0]["error"]["code"], "first_token_timeout", "{text}");
    assert_eq!(events[0]["error"]["message"], "no reply within 2 s");
    assert_eq!(events[1], json!("[DONE]"));
    // Not streamed: the 504 (S-8.5).
    let answer = setup.post_whole(ROUTE, &json!({"prompt": "Hi"}).to_string(), true);
    assert_eq!(error(&answer).0, 504);
    assert_eq!(error(&answer).1, "first_token_timeout");
    setup.finish();
}

#[test]
fn s4_4_s8_6_s8_7_a_stalled_completion_ends_with_the_gateway_s_error_event() {
    let setup = Setup::new(
        "s4_4_s8_6_s8_7_a_stalled_completion_ends_with_the_gateway_s_error_event",
        &with_reply(Reply {
            hold: Some(Hold::AfterChunks(2)),
            ..Reply::default()
        }),
        &[NAME],
        "[timeouts]\nstream_stall_seconds = 1\n",
    );
    let answer = setup.post_whole(
        ROUTE,
        &json!({"prompt": "Hi", "stream": true}).to_string(),
        true,
    );
    let events = data_events(&answer.text());
    let last = events.last().unwrap();
    assert_eq!(
        last["error"]["code"],
        "stream_stall_timeout",
        "{}",
        answer.text()
    );
    assert_eq!(last["error"]["message"], "the reply stalled for 1 s");
    assert!(!answer.text().contains("[DONE]"));
    setup.finish();
}
