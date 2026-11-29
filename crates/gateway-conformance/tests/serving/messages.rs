//! Anthropic Messages and their token count from outside (S-4.6 to S-4.8,
//! S-5.4, S-5.7, S-6.13, S-8.2, S-8.5, S-8.7, S-8.8, S-14.12): the request
//! has its `system` turns moved, is checked before anything is loaded and
//! is passed on to the model server's own route; a stream ends well at
//! `message_stop` (the conductor's ruling for 19.13); every error, in an
//! answer or in a stream, is in Anthropic's shape. The fake llama-server's
//! `/v1/messages` answers in Anthropic's shape, its stream ending at
//! `message_stop` with no `data: [DONE]`.

use gateway_fakes::llama::{BackendError, Control, Hold, Reply, Start, StreamError};
use serde_json::{Value, json};

use super::setup::Setup;

const NAME: &str = "tiny";
const ROUTE: &str = "/v1/messages";
const COUNT: &str = "/v1/messages/count_tokens";

fn with_reply(reply: Reply) -> Control {
    Control::every_start(Start {
        reply,
        ..Start::default()
    })
}

/// Each event of `text`: its name (empty when none) and its data.
fn events(text: &str) -> Vec<(String, Value)> {
    text.split("\n\n")
        .filter_map(|event| {
            let name = event
                .lines()
                .find_map(|line| line.strip_prefix("event: "))
                .unwrap_or_default();
            let data = event.lines().find_map(|line| line.strip_prefix("data: "))?;
            let data = serde_json::from_str(data).unwrap_or_else(|_| json!(data));
            Some((name.to_owned(), data))
        })
        .collect()
}

/// An Anthropic error body's status, type and message.
fn anthropic(answer: &gateway_conformance::http::RawResponse) -> (u16, String, String) {
    assert_eq!(answer.header("content-type"), Some("application/json"));
    let body = answer.json().unwrap();
    assert_eq!(body["type"], "error", "{body}");
    assert_eq!(body["request_id"], Value::Null, "{body}");
    (
        answer.status,
        body["error"]["type"].as_str().unwrap().to_owned(),
        body["error"]["message"].as_str().unwrap().to_owned(),
    )
}

#[test]
fn s4_6_s5_7_s6_13_a_message_is_passed_on_plain_and_streamed() {
    let setup = Setup::new(
        "s4_6_s5_7_s6_13_a_message_is_passed_on_plain_and_streamed",
        &with_reply(Reply {
            content: "One two".to_owned(),
            ..Reply::default()
        }),
        &[NAME],
        "",
    );
    let body = json!({"max_tokens": 64, "messages": [
        {"role": "system", "content": "Be brief."},
        {"role": "user", "content": "Hi"}],
        "thinking": {"type": "enabled", "budget_tokens": 2048}, "conversation_id": "x"});
    // Keyless from this computer (S-3.2).
    let answer = setup.post_whole(ROUTE, &body.to_string(), false);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let reply = answer.json().unwrap();
    assert_eq!(reply["type"], "message");
    assert_eq!(reply["content"][0]["text"], "One two");
    let sent = setup.received(ROUTE);
    assert_eq!(
        sent[0].json().unwrap(),
        json!({"max_tokens": 64, "messages": [{"role": "user", "content": "Hi"}],
            "thinking": {"type": "enabled", "budget_tokens": 2048},
            "model": NAME, "system": "Be brief."})
    );
    assert_eq!(
        sent[0].header("authorization"),
        Some(format!("Bearer {}", setup.server_key()).as_str())
    );
    // Streamed, with the key as `x-api-key` (S-3.1).
    let x_api_key = format!("x-api-key: {}", setup.found.api_key);
    let streamed = json!({"model": NAME, "max_tokens": 64, "stream": true,
        "messages": [{"role": "user", "content": "Hi"}]});
    let answer = setup.post_whole_with(ROUTE, &streamed.to_string(), &[&x_api_key]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let got = events(&answer.text());
    assert_eq!(got.first().unwrap().0, "message_start");
    assert_eq!(got.last().unwrap().0, "message_stop", "{}", answer.text());
    assert!(
        got.iter().all(|(name, _)| name != "error"),
        "{}",
        answer.text()
    );
    assert!(!answer.text().contains("[DONE]"));
    setup.finish();
}

#[test]
fn s4_8_s8_7_a_stream_ending_before_message_stop_gets_event_error() {
    let setup = Setup::new(
        "s4_8_s8_7_a_stream_ending_before_message_stop_gets_event_error",
        &with_reply(Reply {
            end_without_done: true,
            ..Reply::default()
        }),
        &[NAME],
        "",
    );
    let body =
        json!({"max_tokens": 8, "stream": true, "messages": [{"role": "user", "content": "Hi"}]});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    let got = events(&answer.text());
    let (name, last) = got.last().unwrap();
    assert_eq!(name, "error", "{}", answer.text());
    assert_eq!(last["type"], "error");
    assert_eq!(last["error"]["type"], "api_error");
    let message = last["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with(&format!("could not reach llama-server for model {NAME}: ")),
        "{message}"
    );
    setup.finish();
}

#[test]
fn s4_8_s8_8_the_model_server_s_stream_error_is_event_error() {
    let setup = Setup::new(
        "s4_8_s8_8_the_model_server_s_stream_error_is_event_error",
        &with_reply(Reply {
            stream_error: Some(StreamError {
                after_chunks: 2,
                error: json!({"code": 400, "message": "the request exceeds the available context size", "type": "exceed_context_size_error"}),
            }),
            ..Reply::default()
        }),
        &[NAME],
        "",
    );
    let body =
        json!({"max_tokens": 8, "stream": true, "messages": [{"role": "user", "content": "Hi"}]});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    let got = events(&answer.text());
    assert_eq!(
        got.last().unwrap(),
        &(
            "error".to_owned(),
            json!({"type": "error", "request_id": null, "error": {"type": "invalid_request_error",
                "message": "the request exceeds the available context size"}})
        ),
        "{}",
        answer.text()
    );
    setup.finish();
}

#[test]
fn s4_8_s8_2_s8_5_an_early_stream_s_error_is_event_error() {
    let setup = Setup::new(
        "s4_8_s8_2_s8_5_an_early_stream_s_error_is_event_error",
        &with_reply(Reply {
            hold: Some(Hold::BeforeHeaders),
            ..Reply::default()
        }),
        &[NAME],
        "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 2\n",
    );
    let body =
        json!({"max_tokens": 8, "stream": true, "messages": [{"role": "user", "content": "Hi"}]});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let text = answer.text();
    assert!(text.starts_with(": keep-alive\n\n"), "{text}");
    assert!(!text.contains("[DONE]"), "{text}");
    assert_eq!(
        events(&text),
        vec![(
            "error".to_owned(),
            json!({"type": "error", "request_id": null,
                "error": {"type": "api_error", "message": "no reply within 2 s"}})
        )]
    );
    setup.finish();
}

#[test]
fn s4_8_s4_18_s5_4_errors_come_in_anthropic_s_shape_before_anything_is_sent() {
    let setup = Setup::new(
        "s4_8_s4_18_s5_4_errors_come_in_anthropic_s_shape",
        &with_reply(Reply {
            error: Some(BackendError::new(429, "unavailable_error", "busy")),
            ..Reply::default()
        }),
        &[NAME],
        "",
    );
    let cases = [
        (
            json!({"messages": []}),
            400,
            "invalid_request_error",
            "max_tokens: required field is missing",
        ),
        (
            json!({"max_tokens": 1, "messages": [{"role": "tool", "content": "x"}]}),
            400,
            "invalid_request_error",
            "messages.0.role: must be one of user, assistant",
        ),
        (
            json!({"model": "nope", "max_tokens": 1, "messages": []}),
            404,
            "not_found_error",
            "The model `nope` does not exist.",
        ),
    ];
    for (body, status, kind, message) in cases {
        let answer = setup.post_whole(ROUTE, &body.to_string(), true);
        assert_eq!(
            anthropic(&answer),
            (status, kind.to_owned(), message.to_owned()),
            "{body}"
        );
    }
    assert!(setup.received(ROUTE).is_empty(), "nothing was sent");
    // The model server's own error keeps its status and message.
    let body = json!({"max_tokens": 1, "messages": [{"role": "user", "content": "Hi"}]});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(
        anthropic(&answer),
        (429, "rate_limit_error".to_owned(), "busy".to_owned())
    );
    setup.finish();
}

#[test]
fn s4_7_s14_12_a_count_is_passed_on_with_no_picture_link() {
    let setup = Setup::new(
        "s4_7_s14_12_a_count_is_passed_on_with_no_picture_link",
        &Control::default(),
        &[NAME],
        "",
    );
    let body = json!({"messages": [{"role": "user", "content": [
        {"type": "text", "text": "What is this?"},
        {"type": "image", "source": {"type": "url", "url": "https://example.com/cat.png"}}]}],
        "cancel_token": "c"});
    let answer = setup.post_whole(COUNT, &body.to_string(), false);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let count = answer.json().unwrap();
    assert!(count["input_tokens"].as_u64().unwrap() > 0, "{count}");
    let sent = setup.received(COUNT);
    assert_eq!(sent.len(), 1);
    let sent_body = sent[0].json().unwrap();
    assert_eq!(sent_body["model"], NAME);
    assert!(sent_body.get("cancel_token").is_none());
    assert_eq!(
        sent_body["messages"][0]["content"][1]["source"]["media_type"],
        "image/png"
    );
    assert!(!sent[0].body.contains("example.com"), "{}", sent[0].body);
    // Another scheme is refused, and nothing is sent.
    let body = json!({"messages": [{"role": "user", "content": [
        {"type": "image", "source": {"type": "url", "url": "file:///etc/passwd"}}]}]});
    let answer = setup.post_whole(COUNT, &body.to_string(), true);
    assert_eq!(
        anthropic(&answer),
        (
            400,
            "invalid_request_error".to_owned(),
            "Unsupported image URL scheme ('file:'). Send the image over https, or as a base64 data URL.".to_owned()
        )
    );
    assert_eq!(setup.received(COUNT).len(), 1);
    setup.finish();
}
