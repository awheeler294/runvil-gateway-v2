//! What Anthropic receives: the translated body, its headers, the key only
//! inside the endpoint's place, and nothing before S-16.9's checks pass.

use gateway_fakes::provider::AnthropicConfig;
use gateway_fakes::rule::Rule;
use serde_json::json;

use super::setup::{PROVIDER_KEY, Setup, refusal};

/// Decision 476: the endpoint's key replaces a header of the same name in
/// its `headers`, so the provider gets one value; `anthropic-version` from
/// `headers` replaces the default (S-16.1).
#[test]
fn s16_6_s16_1_one_key_and_one_version_when_headers_name_them_too() {
    let lines = super::setup::endpoint_lines(
        ", \"x-api-key\" = \"from-headers\", \"anthropic-version\" = \"2099-01-01\"",
    );
    let custom = Setup::new(
        "s16_6_one_key_one_version",
        &AnthropicConfig::default(),
        &lines,
        "",
    );
    let body = json!({"model": "claude/chat", "messages": [{"role": "user", "content": "hi"}]});
    let answer = custom.chat(&[&custom.found.bearer()], &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let request = &custom.sent()[0];
    // Repeated headers are recorded joined with ", ".
    assert_eq!(request.header("x-api-key"), Some(PROVIDER_KEY));
    assert_eq!(request.header("anthropic-version"), Some("2099-01-01"));
    custom.finish();
    // The same for an OpenAI-style connection's `Authorization`.
    let openai = Setup::new(
        "s16_6_one_authorization",
        &AnthropicConfig::default(),
        &format!(
            "protocol = \"openai\"\napi_key = \"{PROVIDER_KEY}\"\n\
             headers = {{ \"Authorization\" = \"Bearer from-headers\" }}"
        ),
        "",
    );
    let answer = openai.chat(&[&openai.found.bearer()], &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let request = &openai.sent()[0];
    assert_eq!(request.path(), "/v1/chat/completions");
    assert_eq!(
        request.header("authorization"),
        Some(format!("Bearer {PROVIDER_KEY}").as_str())
    );
    openai.finish();
}

#[test]
fn s16_15_s16_14_s16_1_s16_6_s16_11_s16_8_anthropic_receives_its_own_format() {
    let setup = Setup::keyed("s16_15_anthropic_receives", &AnthropicConfig::default(), "");
    let bearer = setup.found.bearer();
    let body = json!({"model": "claude/chat", "messages": [
        {"role": "system", "content": "Be brief."},
        {"role": "user", "content": "hi"}],
        "seed": 5, "cancel_token": "c1", "temperature": 0.5, "stop": "END"});
    let answer = setup.chat(
        &[
            &bearer,
            "X-Caller: mine",
            "anthropic-version: 1999-01-01",
            "anthropic-beta: tools",
        ],
        &body,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let sent = setup.sent();
    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.path(), "/v1/messages");
    assert_eq!(request.header("x-api-key"), Some(PROVIDER_KEY));
    assert_eq!(request.header("anthropic-version"), Some("2023-06-01"));
    assert_eq!(request.header("x-endpoint"), Some("yes"));
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert!(request.header("authorization").is_none());
    assert!(request.header("x-caller").is_none());
    assert!(request.header("anthropic-beta").is_none());
    assert!(!request.body.contains("gateway-key"));
    assert_eq!(
        request.json().unwrap(),
        json!({"model": "claude-up-1", "system": "Be brief.",
            "messages": [{"role": "user", "content": [{"type": "text", "text": "hi"}]}],
            "max_tokens": 4096, "temperature": 0.5, "stop_sequences": ["END"]})
    );
    setup.finish();
}

/// Decision 477 (SPEC-QUESTIONS.md row 44): a user's empty message is left
/// out of what Anthropic receives.
#[test]
fn s16_15_a_users_empty_message_never_reaches_anthropic() {
    let setup = Setup::keyed("s16_15_empty_user", &AnthropicConfig::default(), "");
    let body = json!({"model": "claude/chat", "messages": [
        {"role": "user", "content": "hi"},
        {"role": "assistant", "content": "hello"},
        {"role": "user", "content": ""},
        {"role": "user", "content": "again"}]});
    let answer = setup.chat(&[&setup.found.bearer()], &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        setup.sent()[0].json().unwrap()["messages"],
        json!([
            {"role": "user", "content": [{"type": "text", "text": "hi"}]},
            {"role": "assistant", "content": [{"type": "text", "text": "hello"}]},
            {"role": "user", "content": [{"type": "text", "text": "again"}]},
        ])
    );
    setup.finish();
}

#[test]
fn s16_1_s16_13_the_endpoints_own_version_and_no_key() {
    let setup = Setup::new(
        "s16_1_own_version",
        &AnthropicConfig::default(),
        "protocol = \"anthropic\"\nheaders = { \"Anthropic-Version\" = \"2099-01-01\" }",
        "",
    );
    let answer = setup.chat(
        &[&setup.found.bearer()],
        &json!({"model": "claude/chat", "messages": [{"role": "user", "content": "hi"}]}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let request = &setup.sent()[0];
    assert_eq!(request.header("anthropic-version"), Some("2099-01-01"));
    assert!(request.header("x-api-key").is_none());
    assert!(request.header("authorization").is_none());
    setup.finish();
}

#[test]
fn s16_12_a_redirect_elsewhere_keeps_only_the_version() {
    let setup = Setup::keyed("s16_12_anthropic_redirect", &AnthropicConfig::default(), "");
    let url = setup.provider.as_ref().unwrap().url();
    let moved = Rule::new("/v1/messages", 307, "")
        .header("Location", &format!("{url}/other/messages"))
        .times(1);
    setup.provide(vec![moved]);
    let answer = setup.chat(
        &[&setup.found.bearer()],
        &json!({"model": "claude/chat", "messages": [{"role": "user", "content": "hi"}]}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let sent = setup.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].header("x-api-key"), Some(PROVIDER_KEY));
    assert_eq!(sent[1].path(), "/other/messages");
    assert!(sent[1].header("x-api-key").is_none());
    assert!(sent[1].header("x-endpoint").is_none());
    // The version names the format, so it goes on every hop (decision 461).
    assert_eq!(sent[1].header("anthropic-version"), Some("2023-06-01"));
    setup.finish();
}

#[test]
fn s16_9_checks_come_before_anything_is_sent() {
    let setup = Setup::keyed("s16_9_anthropic_checks", &AnthropicConfig::default(), "");
    let answer = setup.chat(
        &[&setup.found.bearer()],
        &json!({"model": "claude/chat", "n": 2, "messages": []}),
    );
    assert_eq!(refusal(&answer).2, "unsupported_parameter");
    let keyless = setup.chat(&[], &json!({"model": "claude/chat", "messages": []}));
    assert_eq!(keyless.status, 401);
    assert!(setup.sent().is_empty());
    setup.finish();
}
