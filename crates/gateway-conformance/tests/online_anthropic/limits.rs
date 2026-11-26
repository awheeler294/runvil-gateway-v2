//! The time limits on translated replies, and the key kept out of the log.

use std::fs;
use std::time::Duration;

use gateway_conformance::discovery::log_path;
use gateway_conformance::events::EventStream;
use gateway_fakes::provider::{self, AnthropicConfig, ProviderConfig};
use gateway_fakes::rule::Rule;
use serde_json::json;

use super::setup::{PROVIDER_KEY, Setup, data, refusal, rich};

#[test]
fn s8_5_s16_10_a_late_reply_is_504() {
    let setup = Setup::keyed(
        "s8_5_anthropic_late",
        &AnthropicConfig::default(),
        "[timeouts]\nfirst_token_seconds = 1\n",
    );
    provider::write_config(
        &setup.home.root().join("provider"),
        &ProviderConfig {
            delay_ms: 4000,
            ..ProviderConfig::default()
        },
    )
    .unwrap();
    let answer = setup.chat(
        &[&setup.found.bearer()],
        &json!({"model": "claude/chat", "messages": []}),
    );
    let (status, _, code, _) = refusal(&answer);
    assert_eq!((status, code.as_str()), (504, "first_token_timeout"));
    setup.finish();
}

/// Decision 473: a plain reply is read whole before anything is sent, so
/// its first body bytes coming late is 504 `first_token_timeout` (S-8.5),
/// and a stall while it is read is 504 `stream_stall_timeout` (S-8.6).
#[test]
fn s8_5_s8_6_s16_21_a_plain_reply_whose_body_is_late_or_stalls_is_504() {
    let late = AnthropicConfig {
        first_pause_ms: 2500,
        ..AnthropicConfig::default()
    };
    let setup = Setup::keyed(
        "s8_5_plain_body_late",
        &late,
        "[timeouts]
first_token_seconds = 1
stream_stall_seconds = 1
",
    );
    let body = json!({"model": "claude/chat", "messages": []});
    let answer = setup.chat(&[&setup.found.bearer()], &body);
    assert_eq!(
        refusal(&answer),
        (
            504,
            "server_error".into(),
            "first_token_timeout".into(),
            "no reply within 1 s".into()
        )
    );
    let stalls = AnthropicConfig {
        piece_bytes: 20,
        pause_ms: 2500,
        ..AnthropicConfig::default()
    };
    provider::write_config(
        &setup.home.root().join("provider"),
        &ProviderConfig {
            anthropic: stalls,
            ..ProviderConfig::default()
        },
    )
    .unwrap();
    let answer = setup.chat(&[&setup.found.bearer()], &body);
    assert_eq!(
        refusal(&answer),
        (
            504,
            "server_error".into(),
            "stream_stall_timeout".into(),
            "the reply stalled for 1 s".into()
        )
    );
    setup.finish();
}

#[test]
fn s8_2_s16_10_a_slow_translated_stream_starts_early() {
    let setup = Setup::keyed(
        "s8_2_anthropic_early",
        &AnthropicConfig::default(),
        "[timeouts]\nkeepalive_seconds = 1\n",
    );
    provider::write_config(
        &setup.home.root().join("provider"),
        &ProviderConfig {
            delay_ms: 2500,
            ..ProviderConfig::default()
        },
    )
    .unwrap();
    let mut events = EventStream::post(
        setup.found.port,
        "/v1/chat/completions",
        &[&setup.found.bearer()],
        &json!({"model": "claude/chat", "stream": true, "messages": []}).to_string(),
    )
    .unwrap();
    assert_eq!(events.head().status, 200);
    let mut blocks = Vec::new();
    while let Some(block) = events.next_block(Duration::from_secs(10)).unwrap() {
        blocks.push(block);
    }
    assert_eq!(blocks[0], ": keep-alive");
    let text: String = blocks
        .iter()
        .filter(|block| block.starts_with("data: {"))
        .map(|block| {
            data(block)["choices"][0]["delta"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(text, "Hello.");
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    setup.finish();
}

/// The bug report https://github.com/cppalliance/runvil/issues/70: a
/// thinking model's turn ran past a fixed 120-second limit and came back
/// as 502 `upstream_transport`. A long, steady thinking phase is never
/// cut: only a late first word (S-8.5) or a stall between pieces (S-8.6)
/// ends a reply, never its total length.
#[test]
fn s8_5_s8_6_s16_10_a_long_steady_thinking_phase_is_never_cut() {
    let config = AnthropicConfig {
        thinking: (0..8).map(|i| format!("step {i}. ")).collect(),
        text: vec!["Done.".to_owned()],
        pause_ms: 300,
        ..AnthropicConfig::default()
    };
    let setup = Setup::keyed(
        "s8_5_runvil_70_long_thinking",
        &config,
        "[timeouts]\nfirst_token_seconds = 1\nstream_stall_seconds = 1\n",
    );
    let started = std::time::Instant::now();
    let body = json!({"model": "claude/chat", "stream": true, "messages": []});
    let (_, blocks) = setup.stream(&body);
    assert!(started.elapsed() > Duration::from_secs(3));
    assert!(
        blocks.iter().all(|block| !block.contains("\"error\"")),
        "{blocks:?}"
    );
    let thinking: String = blocks[..blocks.len() - 1]
        .iter()
        .map(|block| {
            data(block)["choices"][0]["delta"]["reasoning_content"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(thinking, config.thinking.concat());
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    // A real stall still ends the stream, with S-8.7's event.
    let stalled = AnthropicConfig {
        pause_ms: 2500,
        ..AnthropicConfig::default()
    };
    provider::write_config(
        &setup.home.root().join("provider"),
        &ProviderConfig {
            anthropic: stalled,
            ..ProviderConfig::default()
        },
    )
    .unwrap();
    let (_, blocks) = setup.stream(&body);
    let error = data(blocks.last().unwrap());
    assert_eq!(error["error"]["code"], "stream_stall_timeout");
    assert_eq!(error["error"]["message"], "the reply stalled for 1 s");
    setup.finish();
}

/// D-128, D-129: an event with a name but no `data:`, and a blank line,
/// are not the provider's first word, so the stall limit does not start:
/// a provider that then goes quiet meets the first-word limit (S-8.5).
#[test]
fn s8_5_s8_6_s16_17_an_event_without_data_is_not_the_first_word() {
    let config = AnthropicConfig {
        lead_in: vec!["event: ping".to_owned(), String::new()],
        pause_ms: 2500,
        ..AnthropicConfig::default()
    };
    let setup = Setup::keyed(
        "s8_5_anthropic_dataless_event",
        &config,
        "[timeouts]\nfirst_token_seconds = 1\nstream_stall_seconds = 1\n",
    );
    let body = json!({"model": "claude/chat", "stream": true, "messages": []});
    let (_, blocks) = setup.stream(&body);
    let error = data(blocks.last().unwrap());
    assert_eq!(error["error"]["code"], "first_token_timeout", "{blocks:?}");
    assert_eq!(error["error"]["message"], "no reply within 1 s");
    setup.finish();
}

#[test]
fn s3_15_s16_11_the_provider_key_never_reaches_the_log() {
    let setup = Setup::keyed("s3_15_anthropic_key_not_logged", &rich(), "");
    let bearer = setup.found.bearer();
    let plain = json!({"model": "claude/chat", "messages": []});
    assert_eq!(setup.chat(&[&bearer], &plain).status, 200);
    let streamed = json!({"model": "claude/chat", "stream": true, "messages": []});
    let _ = setup.stream(&streamed);
    setup.provide(vec![Rule::new("/v1/messages", 401, "{\"type\":\"error\",\"error\":{\"type\":\"authentication_error\",\"message\":\"invalid x-api-key\"}}")]);
    assert_eq!(setup.chat(&[&bearer], &plain).status, 401);
    let log = fs::read_to_string(log_path(&setup.home)).unwrap();
    assert!(
        log.contains("/v1/chat/completions"),
        "debug lines are written"
    );
    assert!(!log.contains(PROVIDER_KEY));
    assert!(!log.contains("sk-ant-"));
    setup.finish();
}
