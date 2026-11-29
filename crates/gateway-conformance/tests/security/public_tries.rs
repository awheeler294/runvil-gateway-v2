//! Slowing down repeated wrong-key tries through the public address, from
//! outside (the owner's decision 620; not in the spec), with the stand-in
//! `fake-cloudflared` only. Requests are sent straight to the public
//! address's listener with the `CF-Connecting-IP` header Cloudflare adds.
//! Five failures (no key, a wrong key, a revoked key) from one address
//! lock it: then even the right key gets 429 `too_many_wrong_keys` with
//! `Retry-After`, for a minute; other addresses and the main listener are
//! unchanged; a scope refusal is not a failure; requests naming no address
//! share one bucket; an IPv6 caller counts by its /64; stopping the public
//! address forgets every lock. The lock's growth over time is tested
//! inside (`tunnel/tries-tests.rs`), on a clock the tests choose.

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::TestHome;
use gateway_conformance::discovery::log_path;
use gateway_conformance::http::{RawResponse, exchange};
use gateway_fakes::cloudflared::{self, TunnelConfig};

use super::public_address::{NAME, apply, page, stage, start_with, turn_on};
use super::scopes::key_with;
use super::tests::{finish, send};

/// The lines of gateway.log in `home` that tell of a locked caller,
/// waiting up to 10 seconds for the first one.
fn lock_lines(home: &TestHome) -> (Vec<String>, String) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let log = fs::read_to_string(log_path(home)).unwrap_or_default();
        let lines: Vec<String> = log
            .lines()
            .filter(|line| line.contains("too many wrong API keys"))
            .map(str::to_owned)
            .collect();
        if !lines.is_empty() || Instant::now() > deadline {
            return (lines, log);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `method path` through the public listener at `port`, from `caller` (no
/// `CF-Connecting-IP` when `None`), with `headers`.
fn from(
    port: u16,
    caller: Option<&str>,
    method: &str,
    path: &str,
    headers: &[&str],
) -> RawResponse {
    let mut text = format!("{method} {path} HTTP/1.1\r\nHost: {NAME}\r\nConnection: close\r\n");
    if let Some(caller) = caller {
        text.push_str("CF-Connecting-IP: ");
        text.push_str(caller);
        text.push_str("\r\n");
    }
    for header in headers {
        text.push_str(header);
        text.push_str("\r\n");
    }
    if method == "POST" {
        text.push_str("Content-Length: 0\r\n");
    }
    text.push_str("\r\n");
    exchange(port, &text).unwrap()
}

/// Five failures from `caller`, each a 401.
fn five_failures(port: u16, caller: Option<&str>) {
    for headers in [
        &[][..],
        &["Authorization: Bearer not-the-key"][..],
        &["x-api-key: rvgw-000000000000000000000000000000000000000000000000"][..],
        &["Authorization: Basic Zm9vOmJhcg=="][..],
        &["Authorization: Bearer still-not-the-key"][..],
    ] {
        let answer = from(port, caller, "GET", "/v1/models", headers);
        assert_eq!(
            answer.status,
            401,
            "{caller:?} {headers:?}: {}",
            answer.text()
        );
    }
}

/// Checks `answer` is the 429 for a locked address.
fn locked(answer: &RawResponse) {
    assert_eq!(answer.status, 429, "{}", answer.text());
    let error = &answer.json().unwrap()["error"];
    assert_eq!(error["type"], "rate_limit_error");
    assert_eq!(error["code"], "too_many_wrong_keys");
    let seconds: u64 = answer.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=60).contains(&seconds), "{seconds}");
    assert_eq!(
        error["message"],
        format!("Too many wrong API keys from your address: try again in {seconds} seconds.")
    );
    assert_eq!(answer.header("www-authenticate"), None);
    assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(answer.header("x-frame-options"), Some("DENY"));
}

#[test]
fn d620_five_wrong_keys_lock_the_address_even_for_the_right_key() {
    let (home, gateway, found, tool) =
        start_with("d620_five_wrong_keys_lock", &TunnelConfig::default());
    let port = turn_on(&found, &tool).url_port().unwrap();
    let key = found.bearer();
    let attacker = Some("203.0.113.7");
    five_failures(port, attacker);
    for headers in [&[key.as_str()][..], &[][..]] {
        locked(&from(port, attacker, "GET", "/v1/models", headers));
    }
    // Another address, and the main listener, are unchanged.
    let other = from(port, Some("198.51.100.4"), "GET", "/v1/models", &[&key]);
    assert_eq!(other.status, 200, "{}", other.text());
    for (headers, status) in [
        (&[key.as_str()][..], 200),
        (&["Authorization: Bearer nope"][..], 401),
    ] {
        let answer = send(&found, "GET", "/v1/models", headers, None);
        assert_eq!(answer.status, status, "{}", answer.text());
    }
    // One warning line names the address and the lock, never a key.
    let (lines, log) = lock_lines(&home);
    assert_eq!(lines.len(), 1, "{log}");
    assert!(lines[0].contains("WARN"), "{}", lines[0]);
    assert!(lines[0].contains("203.0.113.7"), "{}", lines[0]);
    assert!(lines[0].contains("locked for 60 seconds"), "{}", lines[0]);
    assert!(!log.contains("not-the-key") && !log.contains(&found.api_key));
    finish(home, gateway);
}

#[test]
fn d620_a_scope_refusal_is_not_a_failure_and_a_valid_key_resets_the_count() {
    let (home, gateway, found, tool) =
        start_with("d620_scope_refusal_not_counted", &TunnelConfig::default());
    let reader = key_with(&found, "reader", "read");
    let port = turn_on(&found, &tool).url_port().unwrap();
    let caller = Some("203.0.113.9");
    let wrong = "Authorization: Bearer not-the-key";
    for _ in 0..3 {
        for _ in 0..4 {
            let answer = from(port, caller, "GET", "/v1/models", &[wrong]);
            assert_eq!(answer.status, 401, "{}", answer.text());
        }
        // A valid key refused for its scope: not a failure, and the count
        // starts again.
        let answer = from(port, caller, "POST", "/admin/unload-model", &[&reader]);
        assert_eq!(answer.status, 403, "{}", answer.text());
        assert_eq!(
            answer.json().unwrap()["error"]["code"],
            "api_key_scope_refused"
        );
    }
    let answer = from(port, caller, "GET", "/v1/models", &[&reader]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    finish(home, gateway);
}

#[test]
fn d620_requests_naming_no_address_share_one_bucket_and_ipv6_counts_by_its_64() {
    let (home, gateway, found, tool) =
        start_with("d620_one_bucket_and_ipv6", &TunnelConfig::default());
    let port = turn_on(&found, &tool).url_port().unwrap();
    let key = found.bearer();
    five_failures(port, None);
    for caller in [None, Some("not an address")] {
        locked(&from(port, caller, "GET", "/v1/models", &[&key]));
    }
    let named = from(port, Some("198.51.100.4"), "GET", "/v1/models", &[&key]);
    assert_eq!(named.status, 200, "{}", named.text());
    // Five addresses of one IPv6 /64 lock all of it, not the next /64.
    for n in 1..=5 {
        let caller = format!("2001:db8:5:6::{n}");
        let answer = from(port, Some(&caller), "GET", "/v1/models", &[]);
        assert_eq!(answer.status, 401, "{caller}: {}", answer.text());
    }
    locked(&from(
        port,
        Some("2001:db8:5:6:ffff::1"),
        "GET",
        "/v1/models",
        &[&key],
    ));
    let next = from(port, Some("2001:db8:5:7::1"), "GET", "/v1/models", &[&key]);
    assert_eq!(next.status, 200, "{}", next.text());
    finish(home, gateway);
}

#[test]
fn d620_stopping_the_public_address_forgets_every_lock() {
    let (home, gateway, found, tool) =
        start_with("d620_stopping_forgets_locks", &TunnelConfig::default());
    let port = turn_on(&found, &tool).url_port().unwrap();
    let key = found.bearer();
    let caller = Some("203.0.113.7");
    five_failures(port, caller);
    locked(&from(port, caller, "GET", "/v1/models", &[&key]));
    // Off with the key, on again from the page.
    assert_eq!(
        stage(&found, std::slice::from_ref(&key), false, "").status,
        200
    );
    assert_eq!(apply(&found, std::slice::from_ref(&key)).status, 200);
    assert_eq!(stage(&found, &page(&found), true, "").status, 200);
    let applied = apply(&found, &page(&found));
    assert_eq!(applied.status, 200, "{}", applied.text());
    let runs = cloudflared::runs(&tool).unwrap();
    assert_eq!(runs.len(), 2, "{runs:?}");
    let port = runs[1].url_port().unwrap();
    let answer = from(port, caller, "GET", "/v1/models", &[&key]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    finish(home, gateway);
}
