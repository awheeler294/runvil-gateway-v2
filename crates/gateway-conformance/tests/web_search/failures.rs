//! When the search provider fails (milestone 16.28): its own error answers
//! keep their status with its message (S-4.18, S-23.9, C-11.2), with the
//! key hidden (S-3.15); a provider that cannot be reached, an answer broken
//! off, not JSON or over 8 MiB (decision 490) are 502s; redirects follow
//! online chat's rule, so the key never reaches another place (decision
//! 489, S-16.12); a key no header can carry is 503. (The 25-second limit is
//! tested inside, where it can be made short.)

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::log_path;
use gateway_fakes::provider::{ProviderConfig, SearchConfig};
use gateway_fakes::rule::Rule;
use serde_json::json;

use super::setup::{SEARCH_KEY, Setup, refusal, section};

/// The path the Gateway asks the fake for.
const SEARCH_PATH: &str = "/res/v1/web/search";

#[test]
fn s4_18_s23_9_c11_2_s3_15_the_provider_s_own_errors_keep_their_status_and_message() {
    let rows = [
        (
            429,
            r#"{"error": {"message": "rate limit for this plan"}}"#.to_owned(),
            "rate_limit_error",
            "upstream_rate_limited",
            "web_search: rate limit for this plan".to_owned(),
        ),
        (
            401,
            format!(r#"{{"error": {{"message": "bad token {SEARCH_KEY}"}}}}"#),
            "authentication_error",
            "upstream_client_error",
            "web_search: bad token <redacted>".to_owned(),
        ),
        (
            422,
            r#"{"type": "ErrorResponse"}"#.to_owned(),
            "invalid_request_error",
            "upstream_client_error",
            r#"web_search: {"type": "ErrorResponse"}"#.to_owned(),
        ),
        (
            500,
            "down\nfor now".to_owned(),
            "server_error",
            "upstream_error",
            "web_search: down for now".to_owned(),
        ),
        (
            503,
            String::new(),
            "server_error",
            "upstream_error",
            "web_search: the search provider answered 503".to_owned(),
        ),
    ];
    let config = ProviderConfig {
        rules: rows
            .iter()
            .map(|(status, body, ..)| Rule::new(SEARCH_PATH, *status, body).times(1))
            .collect(),
        ..ProviderConfig::default()
    };
    let setup = Setup::with("s4_18_s23_9_own_errors", &config, &section(""));
    let body = json!({"query": "rust"});
    for (status, _, kind, code, said) in &rows {
        let answer = setup.search_keyed(&body);
        assert_eq!(
            refusal(&answer),
            (
                *status,
                (*kind).to_owned(),
                (*code).to_owned(),
                said.clone()
            ),
            "{}",
            answer.text()
        );
        assert!(!answer.text().contains(SEARCH_KEY));
    }
    // A long message is cut at 4,096 characters.
    let lengthy = ProviderConfig {
        rules: vec![Rule::new(SEARCH_PATH, 400, &"x".repeat(5000))],
        ..ProviderConfig::default()
    };
    setup.provide(&lengthy);
    let (status, _, _, message) = refusal(&setup.search_keyed(&body));
    assert_eq!((status, message.chars().count()), (400, 4096));
    let log = fs::read_to_string(log_path(&setup.home)).unwrap_or_default();
    assert!(!log.contains(SEARCH_KEY), "{log}");
    setup.finish();
}

#[test]
fn s23_9_c11_2_a_provider_that_cannot_be_reached_is_502_upstream_transport() {
    // Nothing listens on port 9 here.
    let setup = Setup::new(
        "s23_9_cannot_be_reached",
        Vec::new(),
        &section("").replace("{fake}", "http://127.0.0.1:9/res/v1"),
    );
    let (status, kind, code, message) = refusal(&setup.search_keyed(&json!({"query": "rust"})));
    assert_eq!(
        (status, kind.as_str(), code.as_str()),
        (502, "server_error", "upstream_transport")
    );
    assert!(
        message.starts_with("web_search: could not reach the search provider: "),
        "{message}"
    );
    assert!(!message.contains("127.0.0.1"), "{message}");
    setup.finish();
}

#[test]
fn s23_9_c11_2_an_answer_broken_off_or_not_json_is_502() {
    let broken = ProviderConfig {
        search: SearchConfig {
            breaks_off: true,
            ..SearchConfig::default()
        },
        ..ProviderConfig::default()
    };
    let setup = Setup::with("s23_9_broken_off_or_not_json", &broken, &section(""));
    let body = json!({"query": "rust"});
    let (status, _, code, message) = refusal(&setup.search_keyed(&body));
    assert_eq!((status, code.as_str()), (502, "upstream_transport"));
    assert!(
        message.starts_with("web_search: the search provider's answer broke off"),
        "{message}"
    );
    setup.provide(&ProviderConfig {
        rules: vec![Rule::new(SEARCH_PATH, 200, "<html>")],
        ..ProviderConfig::default()
    });
    let (status, _, code, message) = refusal(&setup.search_keyed(&body));
    assert_eq!((status, code.as_str()), (502, "upstream_protocol"));
    assert!(message.starts_with("web_search: "), "{message}");
    setup.finish();
}

#[test]
fn s23_9_d490_an_answer_over_8_mib_is_502_upstream_protocol_while_it_streams() {
    // 9 MiB with no length and no end: waiting for the end would only stop
    // at the 25-second limit, as `upstream_transport`.
    let oversized = ProviderConfig {
        search: SearchConfig {
            oversized: true,
            ..SearchConfig::default()
        },
        ..ProviderConfig::default()
    };
    let setup = Setup::with("s23_9_d490_over_8_mib", &oversized, &section(""));
    let started = Instant::now();
    let answer = setup.search_keyed(&json!({"query": "rust"}));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(
        refusal(&answer),
        (
            502,
            "server_error".to_owned(),
            "upstream_protocol".to_owned(),
            "web_search: the answer is larger than 8 MiB".to_owned()
        )
    );
    setup.finish();
}

#[test]
fn s23_9_s16_12_d489_a_redirect_to_another_server_never_carries_the_key() {
    // The fake's first address redirects to its second, another server on
    // this computer: not followed, so the second sees nothing.
    let elsewhere = ProviderConfig {
        redirect_elsewhere: true,
        ..ProviderConfig::default()
    };
    let setup = Setup::with("s23_9_s16_12_redirect_elsewhere", &elsewhere, &section(""));
    let first = setup.fake.url();
    let first_port: u16 = first.rsplit(':').next().unwrap().parse().unwrap();
    let answer = setup.search_keyed(&json!({"query": "rust"}));
    assert_eq!(
        refusal(&answer),
        (
            502,
            "server_error".to_owned(),
            "upstream_transport".to_owned(),
            "web_search: the search provider redirected to an address that is not allowed"
                .to_owned()
        )
    );
    let sent = setup.sent();
    assert_eq!(sent.len(), 1);
    assert!(sent.iter().all(|record| record.port == first_port));
    assert!(
        sent.iter()
            .filter(|record| record.port != first_port)
            .all(|record| record.header("x-subscription-token").is_none())
    );
    setup.finish();
}

#[test]
fn s23_9_s16_12_d489_redirects_on_the_provider_s_server_carry_the_key_only_inside_its_place() {
    let setup = Setup::new(
        "s23_9_s16_12_redirects_on_the_server",
        vec![json!({"url": "https://a.example/"})],
        &section(""),
    );
    let url = setup.fake.url();
    let moved = |to: &str| {
        Rule::new(SEARCH_PATH, 307, "")
            .header("Location", &format!("{url}{to}"))
            .times(1)
    };
    setup.provide(&ProviderConfig {
        rules: vec![
            moved("/res/v1/moved/web/search"),
            moved("/other/web/search"),
        ],
        search: SearchConfig {
            results: vec![json!({"url": "https://a.example/"})],
            ..SearchConfig::default()
        },
        ..ProviderConfig::default()
    });
    let body = json!({"query": "rust"});
    for _ in 0..2 {
        let answer = setup.search_keyed(&body);
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert!(!answer.text().contains(SEARCH_KEY));
    }
    let sent = setup.sent();
    assert_eq!(sent.len(), 4);
    assert_eq!(sent[1].path(), "/res/v1/moved/web/search");
    assert_eq!(sent[1].header("x-subscription-token"), Some(SEARCH_KEY));
    assert_eq!(sent[3].path(), "/other/web/search");
    assert!(sent[3].header("x-subscription-token").is_none());
    assert!(
        !sent[3]
            .headers
            .values()
            .any(|value| value.contains(SEARCH_KEY))
    );
    setup.finish();
}

#[test]
fn s23_9_s3_15_a_key_no_header_can_carry_is_503_upstream_unavailable() {
    // A control character, written as TOML's escape.
    let setup = Setup::new(
        "s23_9_key_no_header_can_carry",
        Vec::new(),
        &section("").replace(SEARCH_KEY, "BSA-\\u0001-ctl-key-5151"),
    );
    let answer = setup.search_keyed(&json!({"query": "rust"}));
    assert_eq!(
        refusal(&answer),
        (
            503,
            "server_error".to_owned(),
            "upstream_unavailable".to_owned(),
            "web_search: the API key for the search provider cannot be sent in a header".to_owned()
        )
    );
    assert!(setup.sent().is_empty());
    let log = fs::read_to_string(log_path(&setup.home)).unwrap_or_default();
    assert!(!log.contains("ctl-key-5151"), "{log}");
    setup.finish();
}
