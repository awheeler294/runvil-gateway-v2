//! Requests through the public address, from outside, written byte by byte
//! (S-3.22, S-3.5; the owner's rule that every request through it needs
//! the key): without a valid key every path and method is the 401, unknown
//! paths, wrong methods and `OPTIONS` included, and there is no preflight
//! through it; with the key the usual 404 and 405. A request that does not
//! name the public address, by an HTTP/1.0 request with no `Host`, an
//! absolute request target naming another host, or two `Host` headers, is
//! refused. Only the stand-in `fake-cloudflared` runs (REQUIREMENTS.md).

use gateway_conformance::http::{RawResponse, exchange};
use gateway_fakes::cloudflared::TunnelConfig;
use serde_json::json;

use super::public_address::{NAME, start_with, turn_on};
use super::tests::{finish, send};

/// A website the owner allows.
const APP: &str = "http://app.example:3000";

/// Sends `head` (the request line and headers, without the blank line)
/// to `port`.
fn raw(port: u16, head: &str) -> RawResponse {
    exchange(port, &format!("{head}\r\nConnection: close\r\n\r\n")).unwrap()
}

#[test]
fn s3_22_without_the_key_every_path_and_method_is_the_401() {
    let (home, gateway, found, tool) =
        start_with("s3_22_without_the_key_the_401", &TunnelConfig::default());
    // A website the owner allows, so a preflight would be answered on the
    // Gateway's own address.
    let path = format!(
        "/admin/settings/server?revision={}",
        super::public_address::revision(&found)
    );
    let headers = [found.bearer(), "Content-Type: application/json".to_owned()];
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    let body = json!({"cors_origins": [APP]}).to_string();
    assert_eq!(
        send(&found, "PATCH", &path, &headers, Some(&body)).status,
        200
    );
    let applied = super::public_address::apply(&found, &[found.bearer()]);
    assert_eq!(applied.status, 200, "{}", applied.text());
    let run = turn_on(&found, &tool);
    let port = run.url_port().unwrap();
    let key = format!("Authorization: Bearer {}", found.api_key);
    let preflight = format!(
        "Origin: {APP}\r\nAccess-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: authorization"
    );
    // Each try comes from an address of its own, so none is locked for too
    // many wrong keys (decision 620, `public_tries.rs`).
    for (n, (line, extra)) in [
        ("GET /no/such/path HTTP/1.1", ""),
        ("DELETE /v1/models HTTP/1.1", ""),
        ("OPTIONS /v1/chat/completions HTTP/1.1", preflight.as_str()),
        ("OPTIONS /v1/models HTTP/1.1", ""),
        ("POST /admin/identity HTTP/1.1", "Content-Length: 0"),
        ("GET /admin/config HTTP/1.1", ""),
        ("GET /health HTTP/1.1", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let mut head = format!("{line}\r\nHost: {NAME}");
        if !extra.is_empty() {
            head = format!("{head}\r\n{extra}");
        }
        let answer = raw(port, &format!("{head}\r\nCF-Connecting-IP: 198.51.100.{n}"));
        assert_eq!(answer.status, 401, "{line}: {}", answer.text());
        assert_eq!(answer.json().unwrap()["error"]["code"], "unauthorized");
        assert_eq!(answer.header("access-control-allow-origin"), None);
        assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
        // A wrong key is refused the same way.
        let wrong = raw(
            port,
            &format!(
                "{head}\r\nAuthorization: Bearer not-the-key\r\nCF-Connecting-IP: 203.0.113.{n}"
            ),
        );
        assert_eq!(wrong.status, 401, "{line}: {}", wrong.text());
    }
    // With the key: the usual answers, and no preflight.
    for (line, extra, status) in [
        ("GET /no/such/path HTTP/1.1", "", 404),
        ("DELETE /v1/models HTTP/1.1", "", 405),
        (
            "OPTIONS /v1/chat/completions HTTP/1.1",
            preflight.as_str(),
            405,
        ),
    ] {
        let mut head = format!("{line}\r\nHost: {NAME}\r\n{key}");
        if !extra.is_empty() {
            head = format!("{head}\r\n{extra}");
        }
        let answer = raw(port, &head);
        assert_eq!(answer.status, status, "{line}: {}", answer.text());
        assert_eq!(answer.header("access-control-allow-origin"), None);
    }
    finish(home, gateway);
}

#[test]
fn s3_5_s3_22_a_request_that_does_not_name_the_public_address_is_refused() {
    let (home, gateway, found, tool) =
        start_with("s3_22_requests_not_naming_it", &TunnelConfig::default());
    let run = turn_on(&found, &tool);
    let port = run.url_port().unwrap();
    let key = format!("Authorization: Bearer {}", found.api_key);
    // It is served when named, the same request every time.
    let named = raw(
        port,
        &format!("GET /v1/models HTTP/1.1\r\nHost: {NAME}\r\n{key}"),
    );
    assert_eq!(named.status, 200, "{}", named.text());
    for head in [
        format!("GET /v1/models HTTP/1.0\r\n{key}"),
        format!("GET http://127.0.0.1:{port}/v1/models HTTP/1.1\r\nHost: {NAME}\r\n{key}"),
        format!(
            "GET https://other-name.trycloudflare.com/v1/models HTTP/1.1\r\nHost: {NAME}\r\n{key}"
        ),
        format!("GET /v1/models HTTP/1.1\r\nHost: {NAME}\r\nHost: 127.0.0.1:{port}\r\n{key}"),
        format!("GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nHost: {NAME}\r\n{key}"),
    ] {
        let answer = raw(port, &head);
        assert!(
            answer.status == 403 || answer.status == 400,
            "{head}: {} {}",
            answer.status,
            answer.text()
        );
        assert_ne!(answer.status, 200, "{head}");
    }
    finish(home, gateway);
}

#[test]
fn s3_21_an_address_named_on_an_error_line_is_never_taken() {
    let config = TunnelConfig {
        lines: vec![
            "2026-11-28T10:00:00Z ERR failed to request quick Tunnel: Post \"https://api.trycloudflare.com/tunnel\": dial tcp: i/o timeout".to_owned(),
            "2026-11-28T10:00:01Z INF Requesting new quick Tunnel on https://api.trycloudflare.com".to_owned(),
            "2026-11-28T10:00:02Z WRN retrying https://other-name.trycloudflare.com after an error".to_owned(),
        ],
        ..TunnelConfig::default()
    };
    let (home, gateway, found, tool) = start_with("s3_21_error_lines_never_taken", &config);
    let run = turn_on(&found, &tool);
    let now = super::public_address::entry(&found);
    assert_eq!(now["state"], "running", "{now}");
    assert_eq!(now["address"], gateway_fakes::cloudflared::DEFAULT_ADDRESS);
    // The names on those lines are not admitted.
    let port = run.url_port().unwrap();
    let key = format!("Authorization: Bearer {}", found.api_key);
    for host in ["api.trycloudflare.com", "other-name.trycloudflare.com"] {
        let answer = raw(
            port,
            &format!("GET /v1/models HTTP/1.1\r\nHost: {host}\r\n{key}"),
        );
        assert_eq!(answer.status, 403, "{host}");
    }
    finish(home, gateway);
}

#[test]
fn s3_21_s1_24_a_stop_while_it_starts_ends_cloudflared_at_once() {
    // It never reports an address: the start would wait its 30 seconds.
    let config = TunnelConfig {
        report: false,
        ..TunnelConfig::default()
    };
    let (home, gateway, found, tool) = start_with("s3_21_stop_while_starting", &config);
    let staged =
        super::public_address::stage(&found, &super::public_address::page(&found), true, "");
    assert_eq!(staged.status, 200, "{}", staged.text());
    let page = super::public_address::page(&found);
    let applying = {
        let found = found.clone();
        std::thread::spawn(move || super::public_address::apply(&found, &page))
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let run = loop {
        if let Some(run) = gateway_fakes::cloudflared::runs(&tool).unwrap().pop() {
            break run;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "cloudflared never started"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert!(gateway_fakes::cloudflared::alive(&run));
    let stopping = std::time::Instant::now();
    let answer = send(
        &found,
        "POST",
        "/shutdown",
        &[&found.bearer(), "Content-Length: 0"],
        None,
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    assert!(
        super::public_address::gone(&run),
        "cloudflared outlived the stop"
    );
    assert!(
        stopping.elapsed() < std::time::Duration::from_secs(10),
        "{:?}",
        stopping.elapsed()
    );
    let _ = applying.join();
    gateway.wait(std::time::Duration::from_secs(60)).unwrap();
    home.remove().unwrap();
}

#[test]
fn s3_22_a_malformed_request_line_gets_a_bare_400() {
    let (home, gateway, found, tool) =
        start_with("s3_22_malformed_request_line", &TunnelConfig::default());
    let run = turn_on(&found, &tool);
    let port = run.url_port().unwrap();
    let answer = exchange(port, "NOT A REQUEST LINE\r\n\r\n").unwrap();
    assert_eq!(answer.status, 400, "{}", answer.text());
    // Nothing of the Gateway's in it: no body, no key, no address.
    assert!(answer.body.is_empty(), "{}", answer.text());
    finish(home, gateway);
}
