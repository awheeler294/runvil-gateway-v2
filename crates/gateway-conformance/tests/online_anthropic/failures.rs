//! Failures: a body that breaks off or is not JSON, and Anthropic's own
//! error answers.

use gateway_fakes::provider::AnthropicConfig;
use gateway_fakes::rule::Rule;
use serde_json::json;

use super::setup::{Setup, data, refusal};

#[test]
fn s8_7_s16_17_c4_3_a_stream_that_breaks_off_ends_with_upstream_transport() {
    let config = AnthropicConfig {
        break_after: Some(4),
        ..AnthropicConfig::default()
    };
    let setup = Setup::keyed("s8_7_anthropic_breaks", &config, "");
    let body = json!({"model": "claude/chat", "stream": true, "messages": []});
    let (_, blocks) = setup.stream(&body);
    let error = data(blocks.last().unwrap());
    assert_eq!(error["error"]["type"], "server_error");
    assert_eq!(error["error"]["code"], "upstream_transport");
    let message = error["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("could not reach the provider for model claude/chat: "),
        "{message}"
    );
    assert!(blocks.iter().all(|block| block != "data: [DONE]"));
    setup.finish();
}

#[test]
fn s16_21_a_plain_reply_that_breaks_off_is_502_upstream_transport() {
    let config = AnthropicConfig {
        piece_bytes: 10,
        break_after: Some(2),
        ..AnthropicConfig::default()
    };
    let setup = Setup::keyed("s16_21_plain_breaks", &config, "");
    let answer = setup.chat(
        &[&setup.found.bearer()],
        &json!({"model": "claude/chat", "messages": []}),
    );
    let (status, kind, code, message) = refusal(&answer);
    assert_eq!(
        (status, kind.as_str(), code.as_str()),
        (502, "server_error", "upstream_transport"),
        "{message}"
    );
    assert!(message.starts_with("could not reach the provider for model claude/chat: "));
    setup.finish();
}

#[test]
fn s16_21_s16_16_a_plain_reply_that_is_not_json_is_502_upstream_protocol() {
    let config = AnthropicConfig {
        not_json: true,
        ..AnthropicConfig::default()
    };
    let setup = Setup::keyed("s16_21_not_json", &config, "");
    let answer = setup.chat(
        &[&setup.found.bearer()],
        &json!({"model": "claude/chat", "messages": []}),
    );
    let (status, kind, code, message) = refusal(&answer);
    assert_eq!(
        (status, kind.as_str(), code.as_str()),
        (502, "server_error", "upstream_protocol"),
        "{message}"
    );
    assert!(
        message.starts_with("could not read the reply from the provider for model claude/chat: "),
        "{message}"
    );
    setup.finish();
}

#[test]
fn s16_21_s8_31_c4_4_anthropics_error_answers_keep_status_words_and_wait() {
    let setup = Setup::keyed("s16_21_anthropic_errors", &AnthropicConfig::default(), "");
    let error = |kind: &str, message: &str| {
        json!({"type": "error", "error": {"type": kind, "message": message}}).to_string()
    };
    setup.provide(vec![
        Rule::new(
            "/v1/messages",
            429,
            &error(
                "rate_limit_error",
                "Number of request tokens has exceeded your per-minute rate limit",
            ),
        )
        .header("Retry-After", "30")
        .header("content-type", "application/json")
        .times(1),
        Rule::new(
            "/v1/messages",
            529,
            &error("overloaded_error", "Overloaded"),
        )
        .times(1),
        Rule::new(
            "/v1/messages",
            400,
            &error(
                "invalid_request_error",
                "prompt is too long: 250000 tokens > 200000 maximum",
            ),
        )
        .times(1),
        Rule::new(
            "/v1/messages",
            401,
            &error("authentication_error", "invalid x-api-key"),
        )
        .times(1),
    ]);
    let bearer = setup.found.bearer();
    let plain = json!({"model": "claude/chat", "messages": []});
    let limited = setup.chat(&[&bearer], &plain);
    assert_eq!(limited.header("retry-after"), Some("30"));
    assert_eq!(
        refusal(&limited),
        (
            429,
            "rate_limit_error".into(),
            "upstream_rate_limited".into(),
            "Number of request tokens has exceeded your per-minute rate limit".into()
        )
    );
    // A streamed chat refused before its stream gets the same JSON answer.
    let streamed = json!({"model": "claude/chat", "stream": true, "messages": []});
    let busy = setup.chat(&[&bearer], &streamed);
    assert_eq!(
        refusal(&busy),
        (
            529,
            "server_error".into(),
            "upstream_error".into(),
            "Overloaded".into()
        )
    );
    let long = setup.chat(&[&bearer], &plain);
    assert_eq!(
        refusal(&long),
        (
            400,
            "invalid_request_error".into(),
            "upstream_client_error".into(),
            "prompt is too long: 250000 tokens > 200000 maximum".into()
        )
    );
    let refused = setup.chat(&[&bearer], &plain);
    assert_eq!(refusal(&refused).1, "authentication_error");
    assert!(refused.header("www-authenticate").is_none());
    setup.finish();
}
