//! The time limits on Google's translated replies, and the key kept out of
//! the log.

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::log_path;
use gateway_fakes::provider::{self, GeminiConfig, ProviderConfig};
use gateway_fakes::rule::Rule;

use super::setup::{PLAIN_PATH, PROVIDER_KEY, Setup, data, hi, refusal, rich, streamed};

#[test]
fn s8_5_s16_10_a_late_reply_is_504() {
    let setup = Setup::keyed(
        "s8_5_google_late",
        &GeminiConfig::default(),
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
    let (status, _, code, _) = refusal(&setup.chat(&[&setup.found.bearer()], &hi()));
    assert_eq!((status, code.as_str()), (504, "first_token_timeout"));
    setup.finish();
}

/// A long, steady stream is never cut (the bug report
/// https://github.com/cppalliance/runvil/issues/70): only a late first word
/// (S-8.5) or a stall between pieces (S-8.6) ends it, never its length.
#[test]
fn s8_5_s8_6_s16_10_a_long_steady_stream_is_never_cut_but_a_stall_ends_it() {
    let config = GeminiConfig {
        thoughts: (0..12).map(|i| format!("step {i}. ")).collect(),
        text: vec!["Done.".to_owned()],
        pause_ms: 600,
        ..GeminiConfig::default()
    };
    let setup = Setup::keyed(
        "s8_5_google_long_stream",
        &config,
        "[timeouts]\nfirst_token_seconds = 2\nstream_stall_seconds = 2\n",
    );
    let started = Instant::now();
    let (_, blocks) = setup.stream(&streamed());
    assert!(started.elapsed() > Duration::from_secs(6));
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
    assert_eq!(thinking, config.thoughts.concat());
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    setup.answer(&GeminiConfig {
        pause_ms: 5000,
        ..GeminiConfig::default()
    });
    let (_, blocks) = setup.stream(&streamed());
    let error = data(blocks.last().unwrap());
    assert_eq!(error["error"]["code"], "stream_stall_timeout");
    assert_eq!(error["error"]["message"], "the reply stalled for 2 s");
    setup.finish();
}

#[test]
fn s3_15_s16_11_the_provider_key_never_reaches_the_log() {
    let setup = Setup::keyed("s3_15_google_key_not_logged", &rich(), "");
    let bearer = setup.found.bearer();
    assert_eq!(setup.chat(&[&bearer], &hi()).status, 200);
    let _ = setup.stream(&streamed());
    setup.provide(vec![Rule::new(
        PLAIN_PATH,
        400,
        "{\"error\":{\"code\":400,\"message\":\"API key not valid.\",\"status\":\"INVALID_ARGUMENT\"}}",
    )]);
    assert_eq!(setup.chat(&[&bearer], &hi()).status, 400);
    let log = fs::read_to_string(log_path(&setup.home)).unwrap();
    assert!(
        log.contains("/v1/chat/completions"),
        "debug lines are written"
    );
    assert!(!log.contains(PROVIDER_KEY));
    assert!(!log.contains("AIza"));
    setup.finish();
}
