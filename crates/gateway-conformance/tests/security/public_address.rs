//! The public address through Cloudflare, from outside (S-3.21, S-3.22,
//! S-3.4, S-3.5, S-3.18, S-2.6, S-1.24), with the stand-in
//! `fake-cloudflared` only: no test ever runs a real tunnel
//! (REQUIREMENTS.md). The stand-in is put where the Gateway keeps its own
//! copy, `<home>/.runvil/cloudflared/`, so nothing is downloaded here (the
//! download is `public_download.rs`). It records the address it was told
//! to tunnel to, which is the public address's own listener, and a port
//! that answers while it lives.
//!
//! Off by default; only the sign-in cookie turns it on (staging or
//! applying); a key turns it off; every request through it needs the key,
//! never the cookie or keyless trust, routes for this computer refuse it
//! and only the public name is admitted in `Host`; it stops at apply-off,
//! at shutdown, and with the Gateway however it ends.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
use gateway_conformance::http::{RawResponse, exchange};
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
use gateway_fakes::cloudflared::{self, DEFAULT_ADDRESS, Run, TunnelConfig};
use serde_json::{Value, json};

use super::scopes::key_with;
use super::tests::{cookie, finish, send};

/// The variable that unlocks the public address in a test build, for
/// these tests of what it does (decision 621: it is locked until the
/// wrong-key slow-down is built; `public_locked.rs`).
pub(super) const UNLOCK: &str = "RUNVIL_TEST_UNLOCK_PUBLIC_ADDRESS";

/// A command for a Gateway in `home` with the public address unlocked.
pub(super) fn unlocked(home: &TestHome) -> GatewayCommand<'_> {
    GatewayCommand::new(home).env(UNLOCK, "1")
}

/// The public name the stand-in reports.
pub(super) const NAME: &str = "fake-quick-tunnel.trycloudflare.com";

/// The Gateway's own `cloudflared` folder in `home`.
pub(super) fn folder(home: &TestHome) -> PathBuf {
    home.home().join(".runvil").join("cloudflared")
}

/// A Gateway on first-run settings, with the stand-in in place, set up
/// with `config`; the stand-in's path.
pub(super) fn start_with(
    test: &str,
    config: &TunnelConfig,
) -> (TestHome, RunningGateway, Discovery, PathBuf) {
    let home = TestHome::new(test).unwrap();
    let tool = cloudflared::install(
        &fake_exe("fake-cloudflared").unwrap(),
        &folder(&home),
        config,
    )
    .unwrap();
    let (gateway, found) = start_live(&home, unlocked(&home)).unwrap();
    (home, gateway, found, tool)
}

/// The headers the Settings page sends: the cookie, from the page itself.
pub(super) fn page(found: &Discovery) -> Vec<String> {
    vec![
        cookie(found),
        "Sec-Fetch-Site: same-origin".to_owned(),
        format!("Origin: http://127.0.0.1:{}", found.port),
    ]
}

/// The settings' revision now.
pub(super) fn revision(found: &Discovery) -> String {
    let answer = send(
        found,
        "GET",
        "/admin/config-dirty",
        &[&found.bearer()],
        None,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()["revision"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Stages `public_tunnel = on` with `credentials`; `query` is added.
pub(super) fn stage(
    found: &Discovery,
    credentials: &[String],
    on: bool,
    query: &str,
) -> RawResponse {
    let path = format!("/admin/settings/server?revision={}{query}", revision(found));
    let mut headers: Vec<&str> = credentials.iter().map(String::as_str).collect();
    headers.push("Content-Type: application/json");
    let body = json!({"public_tunnel": on}).to_string();
    send(found, "PATCH", &path, &headers, Some(&body))
}

/// Applies the staged edit with `credentials`.
pub(super) fn apply(found: &Discovery, credentials: &[String]) -> RawResponse {
    let path = format!("/admin/config-apply?revision={}", revision(found));
    let mut headers: Vec<&str> = credentials.iter().map(String::as_str).collect();
    headers.push("Content-Length: 0");
    send(found, "POST", &path, &headers, None)
}

/// `server.public_tunnel`'s entry in `GET /admin/config`.
pub(super) fn entry(found: &Discovery) -> Value {
    let answer = send(found, "GET", "/admin/config", &[&found.bearer()], None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()["settings"]["server.public_tunnel"].clone()
}

/// Waits up to 60 seconds for the entry's state to be `state`; the entry.
fn wait_for_state(found: &Discovery, state: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let now = entry(found);
        if now["state"] == state || Instant::now() > deadline {
            assert_eq!(now["state"], state, "{now}");
            return now;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Whether nothing is staged.
pub(super) fn nothing_staged(found: &Discovery) -> bool {
    let answer = send(
        found,
        "GET",
        "/admin/config-pending",
        &[&found.bearer()],
        None,
    );
    answer.json().unwrap()["pending"] == false
}

/// Turns it on as the owner does: staged and applied from the page; the
/// stand-in's run.
pub(super) fn turn_on(found: &Discovery, tool: &std::path::Path) -> Run {
    let staged = stage(found, &page(found), true, "");
    assert_eq!(staged.status, 200, "{}", staged.text());
    let applied = apply(found, &page(found));
    assert_eq!(applied.status, 200, "{}", applied.text());
    assert_eq!(applied.json().unwrap()["reloaded"], true);
    let runs = cloudflared::runs(tool).unwrap();
    assert_eq!(runs.len(), 1, "{runs:?}");
    runs[0].clone()
}

/// `method path` through the public address's listener at `port`, with
/// `Host: host` and `headers`.
fn public(port: u16, host: &str, method: &str, path: &str, headers: &[&str]) -> RawResponse {
    let mut text = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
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

/// Waits up to 15 seconds for the stand-in's run to be gone.
pub(super) fn gone(run: &Run) -> bool {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if !cloudflared::alive(run) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

fn sign_in_required(answer: &RawResponse) {
    assert_eq!(answer.status, 403, "{}", answer.text());
    let error = &answer.json().unwrap()["error"];
    assert_eq!(error["code"], "sign_in_required");
    assert_eq!(error["type"], "authentication_error");
    assert_eq!(
        error["message"],
        "Only the owner can turn on the public address: open the Settings page from the tray, or edit gateway.toml."
    );
}

#[test]
fn s3_21_s2_6_it_is_off_by_default_and_reports_its_state() {
    let home = TestHome::new("s3_21_off_by_default").unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home).first_run()).unwrap();
    let now = entry(&found);
    assert_eq!(now["value"], false, "{now}");
    assert_eq!(now["default"], false);
    assert_eq!(now["state"], "off");
    assert_eq!(now["address"], Value::Null);
    assert_eq!(now["error"], Value::Null);
    // The first-run file never turns it on, and nothing is downloaded.
    let written = fs::read_to_string(settings_path(&home)).unwrap();
    assert!(!written.contains("public_tunnel = true"), "{written}");
    assert!(!folder(&home).exists());
    finish(home, gateway);
}

#[test]
fn s3_21_only_the_sign_in_cookie_turns_it_on() {
    let (home, gateway, found, tool) = start_with(
        "s3_21_only_the_cookie_turns_it_on",
        &TunnelConfig::default(),
    );
    let admin = key_with(&found, "helper", "admin");
    // A program with a key can neither stage it on, nor check it in a dry run.
    for credentials in [vec![found.bearer()], vec![admin.clone()]] {
        sign_in_required(&stage(&found, &credentials, true, ""));
        sign_in_required(&stage(&found, &credentials, true, "&dry_run=true"));
        assert!(nothing_staged(&found));
    }
    // The whole document too.
    let (_, mut config) = super::scopes::config(&found);
    config["server"]["public_tunnel"] = json!(true);
    let path = format!("/admin/config?revision={}", revision(&found));
    let body = json!({"config": config}).to_string();
    let put = send(
        &found,
        "PUT",
        &path,
        &[&found.bearer(), "Content-Type: application/json"],
        Some(&body),
    );
    sign_in_required(&put);
    assert!(nothing_staged(&found));
    // The owner stages it; a program cannot apply it, and nothing starts.
    let staged = stage(&found, &page(&found), true, "");
    assert_eq!(staged.status, 200, "{}", staged.text());
    for credentials in [vec![found.bearer()], vec![admin]] {
        sign_in_required(&apply(&found, &credentials));
        assert!(!nothing_staged(&found));
    }
    assert_eq!(entry(&found)["state"], "off");
    assert_eq!(entry(&found)["value"], false);
    assert!(cloudflared::runs(&tool).unwrap().is_empty());
    // The owner applies it: it runs, at the address the stand-in reported.
    let applied = apply(&found, &page(&found));
    assert_eq!(applied.status, 200, "{}", applied.text());
    let now = entry(&found);
    assert_eq!(now["value"], true, "{now}");
    assert_eq!(now["state"], "running");
    assert_eq!(now["address"], DEFAULT_ADDRESS);
    assert_eq!(now["error"], Value::Null);
    let runs = cloudflared::runs(&tool).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(&runs[0].args[..3], ["tunnel", "--no-autoupdate", "--url"]);
    assert!(
        runs[0].args[3].starts_with("http://127.0.0.1:"),
        "{:?}",
        runs[0].args
    );
    assert_ne!(runs[0].url_port(), Some(found.port));
    // Staging something else with a key, keeping it on, is no turning on.
    let other = stage(&found, &[found.bearer()], true, "");
    assert_eq!(other.status, 200, "{}", other.text());
    finish(home, gateway);
}

#[test]
fn s3_22_s3_4_s3_5_every_request_through_it_needs_the_key() {
    let (home, gateway, found, tool) = start_with(
        "s3_22_every_request_needs_the_key",
        &TunnelConfig::default(),
    );
    let reader = key_with(&found, "reader", "read");
    let run = turn_on(&found, &tool);
    let port = run.url_port().unwrap();
    let key = found.bearer();
    let x_api_key = format!("x-api-key: {}", found.api_key);
    // The key lets it in, either way, also with :443 and in other letters.
    for (host, headers) in [
        (NAME, vec![key.as_str()]),
        (NAME, vec![x_api_key.as_str()]),
        (
            "FAKE-Quick-Tunnel.trycloudflare.com:443",
            vec![key.as_str()],
        ),
    ] {
        let answer = public(port, host, "GET", "/v1/models", &headers);
        assert_eq!(answer.status, 200, "{host}: {}", answer.text());
        assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
    }
    // Without it: refused, even /health, even with the cookie or as the page.
    let cookie = cookie(&found);
    let own = format!("Origin: https://{NAME}");
    for (path, headers) in [
        ("/health", vec![]),
        ("/v1/models", vec![]),
        (
            "/admin/status",
            vec![cookie.as_str(), "Sec-Fetch-Site: same-origin"],
        ),
        (
            "/admin/status",
            vec![cookie.as_str(), "Sec-Fetch-Site: same-origin", own.as_str()],
        ),
    ] {
        let answer = public(port, NAME, "GET", path, &headers);
        assert_eq!(answer.status, 401, "{path}: {}", answer.text());
        assert_eq!(answer.json().unwrap()["error"]["code"], "unauthorized");
        assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
        assert_eq!(answer.header("access-control-allow-origin"), None);
    }
    // Routes for this computer only: a bare 403 with the key (without it,
    // the 401 comes first: `public_requests.rs`).
    for (method, path, headers) in [
        ("GET", "/admin/config", vec![key.as_str()]),
        ("POST", "/admin/identity", vec![key.as_str()]),
        ("GET", "/admin/api-keys", vec![key.as_str()]),
        ("POST", "/shutdown", vec![key.as_str()]),
        (
            "GET",
            &format!("/auth?key={}", found.api_key),
            vec![key.as_str()],
        ),
    ] {
        let answer = public(port, NAME, method, path, &headers);
        assert_eq!(answer.status, 403, "{method} {path}: {}", answer.text());
        assert!(answer.body.is_empty(), "{method} {path}");
        assert_eq!(answer.header("x-frame-options"), Some("DENY"));
    }
    // Only the public name in Host.
    for host in [
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        "other.trycloudflare.com".to_owned(),
        format!("{NAME}:8443"),
    ] {
        let answer = public(port, &host, "GET", "/v1/models", &[&key]);
        assert_eq!(answer.status, 403, "{host}");
        assert!(answer.body.is_empty());
    }
    // A named key keeps to its scope.
    let answer = public(port, NAME, "GET", "/v1/models", &[&reader]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = public(port, NAME, "POST", "/admin/unload-model", &[&reader]);
    assert_eq!(answer.status, 403, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["error"]["code"],
        "api_key_scope_refused"
    );
    // Its origin passes the cross-site check while it runs (S-3.18), with
    // no cross-site permission; the main listener is unchanged.
    let answer = send(&found, "GET", "/admin/status", &[&key, &own], None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.header("access-control-allow-origin"), None);
    finish(home, gateway);
}

#[test]
fn s3_21_a_key_turns_it_off_and_it_stops() {
    let (home, gateway, found, tool) =
        start_with("s3_21_a_key_turns_it_off", &TunnelConfig::default());
    let run = turn_on(&found, &tool);
    let port = run.url_port().unwrap();
    let staged = stage(&found, &[found.bearer()], false, "");
    assert_eq!(staged.status, 200, "{}", staged.text());
    let applied = apply(&found, &[found.bearer()]);
    assert_eq!(applied.status, 200, "{}", applied.text());
    let now = entry(&found);
    assert_eq!(now["value"], false, "{now}");
    assert_eq!(now["state"], "off");
    assert_eq!(now["address"], Value::Null);
    assert!(gone(&run), "cloudflared still runs");
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    // Its origin no longer passes.
    let own = format!("Origin: https://{NAME}");
    let answer = send(
        &found,
        "GET",
        "/admin/status",
        &[&found.bearer(), &own],
        None,
    );
    assert_eq!(answer.status, 403, "{}", answer.text());
    finish(home, gateway);
}

#[test]
fn s3_21_s1_24_it_stops_when_the_gateway_stops() {
    let (home, gateway, found, tool) =
        start_with("s3_21_it_stops_with_the_gateway", &TunnelConfig::default());
    let run = turn_on(&found, &tool);
    let answer = send(
        &found,
        "POST",
        "/shutdown",
        &[&found.bearer(), "Content-Length: 0"],
        None,
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    gateway.wait(Duration::from_secs(60)).unwrap();
    assert!(gone(&run), "cloudflared outlived the stop");
    home.remove().unwrap();
}

#[test]
fn s3_21_it_never_outlives_a_gateway_that_is_killed() {
    let (home, gateway, found, tool) = start_with(
        "s3_21_it_never_outlives_the_gateway",
        &TunnelConfig::default(),
    );
    let run = turn_on(&found, &tool);
    gateway.kill().unwrap();
    assert!(gone(&run), "cloudflared outlived the Gateway");
    home.remove().unwrap();
}

#[test]
fn s3_21_on_in_the_file_it_starts_at_each_start() {
    let home = TestHome::new("s3_21_on_in_the_file").unwrap();
    let tool = cloudflared::install(
        &fake_exe("fake-cloudflared").unwrap(),
        &folder(&home),
        &TunnelConfig::default(),
    )
    .unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\npublic_tunnel = true\n\n[hf]\nbase_url = \"{NO_HF}\"\n"
        ),
    )
    .unwrap();
    let (gateway, found) = start_live(&home, unlocked(&home)).unwrap();
    let now = wait_for_state(&found, "running");
    assert_eq!(now["address"], DEFAULT_ADDRESS);
    assert_eq!(cloudflared::runs(&tool).unwrap().len(), 1);
    finish(home, gateway);
}

#[test]
fn s3_21_cloudflared_ending_later_leaves_it_failed() {
    let config = TunnelConfig {
        exit_after_ms: Some(1500),
        ..TunnelConfig::default()
    };
    let (home, gateway, found, tool) = start_with("s3_21_ending_later_is_failed", &config);
    let run = turn_on(&found, &tool);
    let now = wait_for_state(&found, "failed");
    assert_eq!(now["address"], Value::Null);
    let error = now["error"].as_str().unwrap();
    assert!(error.starts_with("cloudflared exited"), "{error}");
    // The Gateway keeps serving this computer; the listener is closed.
    assert_eq!(send(&found, "GET", "/health", &[], None).status, 200);
    let port = run.url_port().unwrap();
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    let log = fs::read_to_string(log_path(&home)).unwrap();
    assert!(
        log.contains("the public address stopped: cloudflared exited"),
        "{log}"
    );
    // It is not started again by itself.
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(cloudflared::runs(&tool).unwrap().len(), 1);
    finish(home, gateway);
}

#[test]
fn s3_21_s2_9_when_it_cannot_start_at_apply_nothing_is_written() {
    let config = TunnelConfig {
        report: false,
        exit_after_ms: Some(0),
        ..TunnelConfig::default()
    };
    let (home, gateway, found, tool) = start_with("s3_21_cannot_start_at_apply", &config);
    let before = fs::read_to_string(settings_path(&home)).unwrap();
    let staged = stage(&found, &page(&found), true, "");
    assert_eq!(staged.status, 200, "{}", staged.text());
    let applied = apply(&found, &page(&found));
    assert_eq!(applied.status, 500, "{}", applied.text());
    let error = &applied.json().unwrap()["error"];
    assert_eq!(error["code"], "apply_reload_failed");
    assert_eq!(
        error["message"],
        "the public address could not start: cloudflared ended without reporting the public address"
    );
    assert_eq!(fs::read_to_string(settings_path(&home)).unwrap(), before);
    assert!(!nothing_staged(&found));
    let now = entry(&found);
    assert_eq!(now["value"], false);
    assert_eq!(now["state"], "off");
    assert_eq!(cloudflared::runs(&tool).unwrap().len(), 1);
    finish(home, gateway);
}
