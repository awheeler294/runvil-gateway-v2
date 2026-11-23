//! Checking a Hugging Face token, from outside (milestone 14.8): `POST
//! /admin/hf/token/validate` asks Hugging Face's `whoami-v2` with the
//! token of S-17.5 and says `missing`, `valid`, `invalid`, `rate_limited`
//! or `unavailable` (S-17.9); it remembers answers, limits each caller to
//! three checks an hour and asks once for the same token at a time
//! (S-17.10). The token goes only to Hugging Face's own address (S-17.4)
//! and never reaches the log (S-3.15).

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, log_path};
use gateway_conformance::http::{RawConnection, RawResponse, request};
use gateway_fakes::hf::{self, HfConfig};
use gateway_fakes::rule::Rule;
use serde_json::{Value, json};

use super::tests::{Setup, cookie, finish, hf_root, refusal, sent, setup_with};

const PATH: &str = "/admin/hf/token/validate";

/// `POST /admin/hf/token/validate` with `headers`.
fn check(found: &Discovery, headers: &[&str]) -> RawResponse {
    request(found.port, "POST", PATH, headers).unwrap()
}

/// The check's 200 answer, as JSON.
fn answer_of(answer: &RawResponse) -> Value {
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()
}

fn said(status: &str, retry: Option<u64>) -> Value {
    json!({"status": status, "retry_after_seconds": retry})
}

/// The token checks the fake Hugging Face received.
fn checks(setup: &Setup) -> Vec<gateway_fakes::record::RequestRecord> {
    sent(setup, "/api/whoami-v2")
}

// From https://github.com/cppalliance/runvil-gateway/issues/25: a made-up
// token saved as the Gateway's own was reported as valid, and nothing
// showed the check ever asked Hugging Face.
#[test]
fn s17_9_s17_5_a_made_up_saved_token_is_invalid() {
    let config = HfConfig {
        tokens: vec!["hf_good_token".to_owned()],
        ..HfConfig::default()
    };
    let setup = setup_with(
        "s17_9_a_made_up_saved_token_is_invalid",
        &config,
        &[("RUST_LOG", "trace")],
        "token = \"hf_invalid123\"\n",
    );
    let key = setup.found.bearer();
    // A program with the key and no token of its own has none (S-3.8);
    // an empty header counts as not sent. Nothing is asked.
    for headers in [
        vec![key.as_str()],
        vec![key.as_str(), "X-Runvil-HF-Token:   "],
    ] {
        assert_eq!(
            answer_of(&check(&setup.found, &headers)),
            said("missing", None)
        );
    }
    assert!(checks(&setup).is_empty());
    // The page: the Gateway's own token, which Hugging Face refuses.
    let cookie = cookie(&setup.found);
    let page = [cookie.as_str(), "Sec-Fetch-Site: same-origin"];
    let answer = check(&setup.found, &page);
    assert_eq!(answer_of(&answer), said("invalid", None));
    let asked = checks(&setup);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "GET");
    assert_eq!(asked[0].target, "/api/whoami-v2");
    assert_eq!(
        asked[0].header("authorization"),
        Some("Bearer hf_invalid123")
    );
    // A caller's own token, trimmed, with the key.
    let own = "X-Runvil-HF-Token:  hf_good_token  ";
    assert_eq!(
        answer_of(&check(&setup.found, &[&key, own])),
        said("valid", None)
    );
    let asked = checks(&setup);
    assert_eq!(asked.len(), 2);
    assert_eq!(
        asked[1].header("authorization"),
        Some("Bearer hf_good_token")
    );
    // A bad header is refused before anything is sent.
    let long = format!("X-Runvil-HF-Token: {}", "t".repeat(513));
    assert_eq!(
        refusal(&check(&setup.found, &[&key, &long])),
        (
            400,
            "malformed_request".to_owned(),
            "The X-Runvil-HF-Token header must be text of at most 512 characters.".to_owned()
        )
    );
    assert_eq!(checks(&setup).len(), 2);
    // Neither token reaches the log (S-3.15).
    let logged = fs::read_to_string(log_path(&setup.home)).unwrap();
    for token in ["hf_invalid123", "hf_good_token"] {
        assert!(!logged.contains(token), "{token} in the log");
    }
    finish(setup);
}

#[test]
fn s17_9_s17_10_s17_4_hugging_face_s_answers_redirects_and_the_caller_s_limit() {
    let config = HfConfig {
        rules: vec![
            Rule::new("/api/whoami-v2", 429, "slow down")
                .header("retry-after", "120")
                .times(1),
            Rule::new("/api/whoami-v2", 503, "busy").times(1),
            Rule::new("/api/whoami-v2", 302, "").times(1),
        ],
        tokens: vec!["t-moved".to_owned()],
        ..HfConfig::default()
    };
    let setup = setup_with("s17_9_s17_10_answers_and_limit", &config, &[], "");
    // The redirect leaves for another host (`localhost`), which must not
    // get the token (S-17.4).
    let port = setup.hf.as_ref().unwrap().port();
    let mut config = config;
    config.rules[2] = config.rules[2].clone().header(
        "location",
        &format!("http://localhost:{port}/api/whoami-v2"),
    );
    hf::write_config(&hf_root(&setup.home), &config).unwrap();
    let key = setup.found.bearer();
    let with = |token: &str| {
        let header = format!("X-Runvil-HF-Token: {token}");
        answer_of(&check(&setup.found, &[&key, &header]))
    };
    assert_eq!(with("t-limited"), said("rate_limited", Some(120)));
    assert_eq!(with("t-busy"), said("unavailable", None));
    // Followed without the token, the other host's 401 says `invalid`.
    assert_eq!(with("t-moved"), said("invalid", None));
    let asked = checks(&setup);
    assert_eq!(asked.len(), 4);
    assert_eq!(asked[2].header("authorization"), Some("Bearer t-moved"));
    assert_eq!(
        asked[3].header("host"),
        Some(format!("localhost:{port}").as_str())
    );
    assert_eq!(asked[3].header("authorization"), None);
    // A kept answer is given without using a check (S-17.10), with the
    // time still to wait.
    let kept = with("t-limited");
    assert_eq!(kept["status"], "rate_limited");
    let left = kept["retry_after_seconds"].as_u64().unwrap();
    assert!((100..=120).contains(&left), "{left}");
    // This caller used its three checks: the fourth token is not sent.
    let fourth = with("t-fourth");
    assert_eq!(fourth["status"], "rate_limited");
    let retry = fourth["retry_after_seconds"].as_u64().unwrap();
    assert!((3500..=3601).contains(&retry), "{retry}");
    assert_eq!(checks(&setup).len(), 4);
    finish(setup);
}

#[test]
fn s17_10_the_same_token_is_checked_once_at_a_time() {
    let config = HfConfig {
        tokens: vec!["hf_slow_token".to_owned()],
        whoami_wait_for: Some("open-whoami".to_owned()),
        ..HfConfig::default()
    };
    let setup = setup_with("s17_10_once_at_a_time", &config, &[], "");
    let port = setup.found.port;
    let key = setup.found.bearer();
    let text = format!(
        "POST {PATH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
         {key}\r\nX-Runvil-HF-Token: hf_slow_token\r\n\r\n"
    );
    let mut first = RawConnection::open(port).unwrap();
    first.send(&text).unwrap();
    let started = Instant::now();
    while checks(&setup).is_empty() {
        assert!(started.elapsed() < Duration::from_secs(10), "never asked");
        std::thread::sleep(Duration::from_millis(20));
    }
    // A second request for the same token waits for the first check.
    let mut second = RawConnection::open(port).unwrap();
    second.send(&text).unwrap();
    second.set_read_timeout(Duration::from_secs(1)).unwrap();
    assert!(second.is_closed().is_err(), "the second answered early");
    second.set_read_timeout(Duration::from_secs(10)).unwrap();
    fs::write(hf_root(&setup.home).join("open-whoami"), b"").unwrap();
    for connection in [&mut first, &mut second] {
        let answer = connection.read_response().unwrap();
        assert_eq!(answer_of(&answer), said("valid", None));
    }
    // One check reached Hugging Face; the next is answered from memory.
    let again = check(&setup.found, &[&key, "X-Runvil-HF-Token: hf_slow_token"]);
    assert_eq!(answer_of(&again), said("valid", None));
    assert_eq!(checks(&setup).len(), 1);
    finish(setup);
}

#[test]
fn s17_9_s17_10_a_check_hugging_face_holds_ends_unavailable_after_10_seconds() {
    // Hugging Face holds the check for a minute; the Gateway gives up
    // after 10 seconds, and a request waiting for that check (S-17.10)
    // waits that long too, then takes its answer.
    let config = HfConfig {
        tokens: vec!["hf_held_token".to_owned()],
        whoami_wait_for: Some("never-opened".to_owned()),
        ..HfConfig::default()
    };
    let setup = setup_with("s17_9_s17_10_a_held_check", &config, &[], "");
    let port = setup.found.port;
    let key = setup.found.bearer();
    let text = format!(
        "POST {PATH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
         {key}\r\nX-Runvil-HF-Token: hf_held_token\r\n\r\n"
    );
    let started = Instant::now();
    let mut first = RawConnection::open(port).unwrap();
    first.send(&text).unwrap();
    while checks(&setup).is_empty() {
        assert!(started.elapsed() < Duration::from_secs(10), "never asked");
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut second = RawConnection::open(port).unwrap();
    second.send(&text).unwrap();
    for connection in [&mut second, &mut first] {
        connection
            .set_read_timeout(Duration::from_secs(45))
            .unwrap();
        let answer = connection.read_response().unwrap();
        assert_eq!(answer_of(&answer), said("unavailable", None));
        let waited = started.elapsed();
        assert!(waited >= Duration::from_secs(10), "{waited:?}");
        assert!(waited < Duration::from_secs(30), "{waited:?}");
    }
    assert_eq!(checks(&setup).len(), 1);
    finish(setup);
}
