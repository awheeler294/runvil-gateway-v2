//! Anthropic's own format to an Anthropic connection (milestone 19.13):
//! `POST /v1/messages` and `/v1/messages/count_tokens` naming its model
//! go to `<base_url>/messages` and `<base_url>/messages/count_tokens` with
//! `system` turns moved, `model` replaced and S-8.17's fields removed,
//! `x-api-key` and `anthropic-version` and nothing of the caller's
//! (S-16.14, S-16.9, S-5.7, S-16.11); the reply comes back as it came, a
//! stream with its event names, the provider's own error body as it came
//! (S-4.8); a keyless caller, another kind of model and an unknown name are
//! refused before anything is sent (S-3.7, S-16.5, S-4.1), in Anthropic's
//! shape.

use std::time::Duration;

use gateway_conformance::http::{RawResponse, send_post};
use gateway_fakes::provider::AnthropicConfig;
use gateway_fakes::rule::Rule;
use serde_json::{Value, json};

use super::setup::{PROVIDER_KEY, Setup, rich};

/// A second model on the connection, of another kind.
const EMBED: &str =
    "[[model]]\nname = \"claude/embed\"\nkind = \"embedding\"\nendpoints = [\"claude\"]\n";

/// `POST path` with `headers` and `body`, its body read whole.
fn send(setup: &Setup, path: &str, headers: &[&str], body: &Value) -> RawResponse {
    let mut connection = send_post(setup.found.port, path, headers, &body.to_string()).unwrap();
    connection
        .set_read_timeout(Duration::from_secs(30))
        .unwrap();
    let mut answer = connection.read_head().unwrap();
    let chunked = answer
        .header("transfer-encoding")
        .is_some_and(|value| value.eq_ignore_ascii_case("chunked"));
    if chunked {
        while let Some(chunk) = connection.read_chunk().unwrap() {
            answer.body.extend(chunk);
        }
    } else {
        let length = answer
            .header("content-length")
            .map_or(0, |length| length.parse().unwrap());
        answer.body = connection.take(length).unwrap();
    }
    answer
}

/// An Anthropic error body's status, type and message.
fn anthropic(answer: &RawResponse) -> (u16, String, String) {
    let body = answer.json().unwrap();
    assert_eq!(body["type"], "error", "{body}");
    (
        answer.status,
        body["error"]["type"].as_str().unwrap().to_owned(),
        body["error"]["message"].as_str().unwrap().to_owned(),
    )
}

#[test]
fn s16_14_s16_9_s5_7_s16_11_a_message_is_passed_on_in_anthropic_s_own_format() {
    let setup = Setup::keyed("s16_14_a_message_is_passed_on", &rich(), "");
    let bearer = setup.found.bearer();
    let body = json!({"model": "claude/chat", "max_tokens": 64, "messages": [
        {"role": "system", "content": "Be brief."},
        {"role": "user", "content": "hi"}],
        "thinking": {"type": "enabled", "budget_tokens": 1024},
        "cancel_token": "c1", "metadata": {"user_id": "u"}});
    let headers = [
        bearer.as_str(),
        "X-Caller: mine",
        "anthropic-version: 1999-01-01",
        "anthropic-beta: tools",
    ];
    let answer = send(&setup, "/v1/messages", &headers, &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let reply = answer.json().unwrap();
    assert_eq!(reply["id"], "msg_rich");
    assert_eq!(reply["type"], "message");
    // The count, never streamed.
    let count = json!({"model": "claude/chat", "messages": [{"role": "user", "content": "hi"}],
        "stream": true});
    let answer = send(&setup, "/v1/messages/count_tokens", &[&bearer], &count);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap(), json!({"input_tokens": 12}));
    let sent = setup.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].path(), "/v1/messages");
    assert_eq!(sent[1].path(), "/v1/messages/count_tokens");
    assert_eq!(
        sent[0].json().unwrap(),
        json!({"model": "claude-up-1", "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}],
            "thinking": {"type": "enabled", "budget_tokens": 1024},
            "metadata": {"user_id": "u"}, "system": "Be brief."})
    );
    for request in &sent {
        assert_eq!(request.header("x-api-key"), Some(PROVIDER_KEY));
        assert_eq!(request.header("anthropic-version"), Some("2023-06-01"));
        assert_eq!(request.header("x-endpoint"), Some("yes"));
        assert!(request.header("authorization").is_none());
        assert!(request.header("x-caller").is_none());
        assert!(request.header("anthropic-beta").is_none());
        assert!(!request.body.contains("gateway-key"));
    }
    setup.finish();
}

#[test]
fn s16_14_s8_7_a_stream_keeps_its_event_names_and_ends_at_message_stop() {
    let setup = Setup::keyed("s16_14_a_stream_keeps_its_events", &rich(), "");
    let bearer = setup.found.bearer();
    let body = json!({"model": "claude/chat", "max_tokens": 64, "stream": true,
        "messages": [{"role": "user", "content": "hi"}]});
    let answer = send(&setup, "/v1/messages", &[&bearer], &body);
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-type"), Some("text/event-stream"));
    assert_eq!(answer.header("cache-control"), Some("no-cache"));
    assert_eq!(answer.header("x-accel-buffering"), Some("no"));
    let text = answer.text();
    assert!(text.contains("event: message_start\n"), "{text}");
    assert!(
        text.trim_end()
            .ends_with("data: {\"type\":\"message_stop\"}"),
        "{text}"
    );
    assert!(!text.contains("\"api_error\""), "{text}");
    setup.finish();
    // A stream that ends before `message_stop` gets the Gateway's error.
    let cut = AnthropicConfig {
        no_message_stop: true,
        ..rich()
    };
    let setup = Setup::keyed("s16_14_s8_7_a_stream_ending_early", &cut, "");
    let bearer = setup.found.bearer();
    let text = send(&setup, "/v1/messages", &[&bearer], &body).text();
    let last = text.trim_end().rsplit("\n\n").next().unwrap();
    let data: Value =
        serde_json::from_str(last.strip_prefix("event: error\ndata: ").unwrap()).unwrap();
    assert_eq!(data["error"]["type"], "api_error", "{text}");
    let message = data["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("could not reach the provider for model claude/chat: "),
        "{message}"
    );
    setup.finish();
}

#[test]
fn s4_8_s16_14_s8_31_the_provider_s_own_error_passes_as_it_came() {
    let setup = Setup::keyed("s4_8_the_provider_s_error_as_it_came", &rich(), "");
    let own = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"},"request_id":"req_9"}"#;
    let mut rule = Rule::new("/v1/messages", 529, own);
    rule.headers
        .insert("content-type".to_owned(), "application/json".to_owned());
    let mut limited = Rule::new("/v1/messages/count_tokens", 429, "slow down");
    limited
        .headers
        .insert("retry-after".to_owned(), "7".to_owned());
    setup.provide(vec![limited, rule]);
    let bearer = setup.found.bearer();
    let body = json!({"model": "claude/chat", "max_tokens": 5, "messages": []});
    let answer = send(&setup, "/v1/messages", &[&bearer], &body);
    assert_eq!(answer.status, 529);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    assert_eq!(answer.text(), own);
    // A body in another shape is made Anthropic's, keeping `Retry-After`.
    let answer = send(&setup, "/v1/messages/count_tokens", &[&bearer], &body);
    assert_eq!(answer.header("retry-after"), Some("7"));
    assert_eq!(
        anthropic(&answer),
        (429, "rate_limit_error".to_owned(), "slow down".to_owned())
    );
    setup.finish();
}

#[test]
fn s3_7_s16_5_s4_1_refusals_come_first_in_anthropic_s_shape() {
    let setup = Setup::keyed("s3_7_s16_5_anthropic_refusals", &rich(), EMBED);
    let bearer = setup.found.bearer();
    let key = [bearer.as_str()];
    let needs_key = "Online models need the Gateway's API key: send Authorization: Bearer <key>.";
    let cases: [(&str, bool, &str, u16, &str, &str); 5] = [
        (
            "/v1/messages",
            false,
            "claude/chat",
            401,
            "authentication_error",
            needs_key,
        ),
        (
            "/v1/messages/count_tokens",
            false,
            "claude/chat",
            401,
            "authentication_error",
            needs_key,
        ),
        (
            "/v1/messages",
            true,
            "nope",
            404,
            "not_found_error",
            "The model `nope` does not exist.",
        ),
        (
            "/v1/messages",
            true,
            "claude/embed",
            400,
            "invalid_request_error",
            "The model `claude/embed` is a embedding model; this route needs a chat model.",
        ),
        (
            "/v1/messages/count_tokens",
            true,
            "claude/embed",
            400,
            "invalid_request_error",
            "The model `claude/embed` is a embedding model; this route needs a chat model.",
        ),
    ];
    for (path, keyed, model, status, kind, message) in cases {
        let body = json!({"model": model, "max_tokens": 5, "messages": []});
        let answer = send(&setup, path, if keyed { &key } else { &[] }, &body);
        assert_eq!(
            anthropic(&answer),
            (status, kind.to_owned(), message.to_owned()),
            "{path} {model}"
        );
    }
    assert!(
        setup.sent().is_empty(),
        "nothing is sent before the checks pass"
    );
    setup.finish();
}
