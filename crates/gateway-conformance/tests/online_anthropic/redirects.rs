//! Redirects from an Anthropic connection (S-16.12, S-16.24; decisions
//! 432, 439, 461): inside the endpoint's place a 307 or 308 sends the same
//! request again, key and body included, and a 301 or 302 turns it into a
//! `GET` without a body; a redirect to a forbidden or nearby address is
//! refused before anything is sent there. (A redirect to another host or
//! from `https` to `http` cannot be faked here, since the fake serves plain
//! `http` on this computer only: the inside tests of `chat/online.rs`
//! cover the headers sent there. A path outside the place: `sending.rs`.)

use gateway_fakes::provider::{self, AnthropicConfig, ProviderConfig};
use gateway_fakes::rule::Rule;
use serde_json::json;

use super::setup::{PROVIDER_KEY, Setup, refusal};

/// A redirect with `status` to `location`, once.
fn moved(status: u16, location: &str) -> Rule {
    Rule::new("/v1/messages", status, "")
        .header("Location", location)
        .times(1)
}

#[test]
fn s16_12_a_same_place_307_or_308_sends_the_key_and_body_again() {
    let setup = Setup::keyed("s16_12_same_place_307", &AnthropicConfig::default(), "");
    let url = setup.provider.as_ref().unwrap().url();
    let body = json!({"model": "claude/chat", "messages": [{"role": "user", "content": "hi"}]});
    // The fake counts each rule's uses by its place in the list, so both
    // are given at once.
    let to = format!("{url}/v1/moved/messages");
    setup.provide(vec![moved(307, &to), moved(308, &to)]);
    for status in [307, 308] {
        let answer = setup.chat(&[&setup.found.bearer()], &body);
        assert_eq!(answer.status, 200, "{status}: {}", answer.text());
    }
    let sent = setup.sent();
    assert_eq!(sent.len(), 4);
    for pair in sent.chunks(2) {
        let (first, again) = (&pair[0], &pair[1]);
        assert_eq!(again.path(), "/v1/moved/messages");
        assert_eq!(again.method, "POST");
        assert_eq!(again.header("x-api-key"), Some(PROVIDER_KEY));
        assert_eq!(again.header("x-endpoint"), Some("yes"));
        assert_eq!(again.header("anthropic-version"), Some("2023-06-01"));
        assert_eq!(again.body, first.body);
    }
    setup.finish();
}

#[test]
fn s16_12_a_301_or_302_becomes_a_get_without_the_body() {
    let setup = Setup::keyed("s16_12_301_get", &AnthropicConfig::default(), "");
    let url = setup.provider.as_ref().unwrap().url();
    let body = json!({"model": "claude/chat", "messages": []});
    let to = format!("{url}/v1/moved/messages");
    setup.provide(vec![moved(301, &to), moved(302, &to)]);
    for status in [301, 302] {
        // The fake answers a `GET` of a Messages address with 404.
        let answer = setup.chat(&[&setup.found.bearer()], &body);
        assert_eq!(refusal(&answer).0, 404, "{status}");
    }
    let sent = setup.sent();
    assert_eq!(sent.len(), 4);
    for again in sent.iter().skip(1).step_by(2) {
        assert_eq!(again.method, "GET");
        assert!(again.body.is_empty());
        assert!(again.header("content-type").is_none());
        // Still inside the place: the key goes along.
        assert_eq!(again.header("x-api-key"), Some(PROVIDER_KEY));
    }
    setup.finish();
}

#[test]
fn s16_12_s16_24_a_redirect_to_a_forbidden_or_nearby_address_is_refused() {
    let setup = Setup::keyed("s16_12_forbidden_redirect", &AnthropicConfig::default(), "");
    let port = setup.provider.as_ref().unwrap().url();
    let port = port.rsplit(':').next().unwrap().to_owned();
    let body = json!({"model": "claude/chat", "messages": []});
    let locations = [
        // A cloud metadata address.
        "http://169.254.169.254/latest/meta-data".to_owned(),
        // This computer by another name than the one written by hand.
        format!("http://localhost:{port}/v1/messages"),
    ];
    setup.provide(locations.iter().map(|to| moved(307, to)).collect());
    for location in locations {
        let answer = setup.chat(&[&setup.found.bearer()], &body);
        let (status, _, code, message) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (502, "upstream_connect"),
            "{location}: {message}"
        );
        assert!(message.starts_with("could not reach the provider for model claude/chat: "));
    }
    // Another port on this computer.
    let elsewhere = ProviderConfig {
        redirect_elsewhere: true,
        ..ProviderConfig::default()
    };
    provider::write_config(&setup.home.root().join("provider"), &elsewhere).unwrap();
    let answer = setup.chat(&[&setup.found.bearer()], &body);
    assert_eq!(refusal(&answer).2, "upstream_connect");
    assert_eq!(
        setup.sent().len(),
        3,
        "nothing is sent past a refused redirect"
    );
    setup.finish();
}
