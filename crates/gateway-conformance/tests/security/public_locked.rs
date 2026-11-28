//! The public address locked, from outside (the owner's decision 621,
//! milestone 18.8): until the wrong-key slow-down is built nobody turns it
//! on, the owner with the sign-in cookie included; a `gateway.toml` that
//! already says `public_tunnel = true` does not start it (it stays `off`,
//! with why as its `error`, and a log line); turning it off still works;
//! and nothing is ever downloaded. These Gateways run without the test
//! build's unlocking variable.

use std::fs;
use std::time::Duration;

use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
use gateway_conformance::http::RawResponse;
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::cloudflared::{self, TunnelConfig};
use gateway_fakes::github::{self, GithubConfig};
use serde_json::{Value, json};

use super::public_address::{apply, entry, folder, nothing_staged, page, revision, stage};
use super::scopes::key_with;
use super::tests::{finish, send};

/// Why it cannot be turned on yet.
const LOCKED: &str =
    "The public address is not available yet: it waits for the wrong-key slow-down.";

/// A settings file that turns it on.
fn on_in_the_file(home: &TestHome) {
    let settings = settings_path(home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\npublic_tunnel = true\n\n[hf]\nbase_url = \"{NO_HF}\"\n"
        ),
    )
    .unwrap();
}

/// A locked Gateway with the stand-in in place, so a start would show;
/// the settings file turns it on when `on`. The stand-in's path.
fn start(test: &str, on: bool) -> (TestHome, RunningGateway, Discovery, std::path::PathBuf) {
    let home = TestHome::new(test).unwrap();
    let tool = cloudflared::install(
        &fake_exe("fake-cloudflared").unwrap(),
        &folder(&home),
        &TunnelConfig::default(),
    )
    .unwrap();
    if on {
        on_in_the_file(&home);
    }
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    (home, gateway, found, tool)
}

/// The refusal of turning it on: 422 `config_write_rejected`, one problem
/// at `server.public_tunnel` (E-1.5) whose pointer ends with `pointer`.
fn locked(answer: &RawResponse, pointer: &str) {
    assert_eq!(answer.status, 422, "{}", answer.text());
    let error = &answer.json().unwrap()["error"];
    assert_eq!(error["code"], "config_write_rejected", "{error}");
    assert_eq!(error["type"], "invalid_request_error");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains(LOCKED), "{message}");
    let errors = error["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{error}");
    assert_eq!(errors[0]["message"], LOCKED);
    assert_eq!(errors[0]["pointer"], pointer, "{error}");
    assert_eq!(errors[0]["hint"], "Leave server.public_tunnel off for now.");
}

#[test]
fn d621_nobody_turns_it_on_the_owner_included() {
    let (home, gateway, found, tool) = start("d621_nobody_turns_it_on", false);
    let admin = key_with(&found, "helper", "admin");
    for credentials in [page(&found), vec![found.bearer()], vec![admin]] {
        locked(&stage(&found, &credentials, true, ""), "/public_tunnel");
        locked(
            &stage(&found, &credentials, true, "&dry_run=true"),
            "/public_tunnel",
        );
        assert!(nothing_staged(&found));
    }
    // The whole document, from the page.
    let (_, mut config) = super::scopes::config(&found);
    config["server"]["public_tunnel"] = json!(true);
    let path = format!("/admin/config?revision={}", revision(&found));
    let body = json!({"config": config}).to_string();
    let mut headers = page(&found);
    headers.push("Content-Type: application/json".to_owned());
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    locked(
        &send(&found, "PUT", &path, &headers, Some(&body)),
        "/config/server/public_tunnel",
    );
    assert!(nothing_staged(&found));
    let now = entry(&found);
    assert_eq!(now["value"], false, "{now}");
    assert_eq!(now["state"], "off");
    assert_eq!(now["error"], Value::Null);
    assert!(cloudflared::runs(&tool).unwrap().is_empty());
    finish(home, gateway);
}

#[test]
fn d621_on_in_the_file_it_is_not_started_and_off_still_works() {
    let (home, gateway, found, tool) = start("d621_on_in_the_file", true);
    std::thread::sleep(Duration::from_secs(1));
    let now = entry(&found);
    assert_eq!(now["value"], true, "{now}");
    assert_eq!(now["state"], "off");
    assert_eq!(now["address"], Value::Null);
    assert_eq!(now["error"], LOCKED);
    assert!(cloudflared::runs(&tool).unwrap().is_empty());
    let log = fs::read_to_string(log_path(&home)).unwrap();
    assert!(
        log.contains(&format!(
            "gateway.toml turns the public address on, but it was not started: {LOCKED}"
        )),
        "{log}"
    );
    // Applying an edit that keeps it on starts nothing.
    let kept = stage(&found, &page(&found), true, "");
    assert_eq!(kept.status, 200, "{}", kept.text());
    let applied = apply(&found, &page(&found));
    assert_eq!(applied.status, 200, "{}", applied.text());
    assert_eq!(entry(&found)["state"], "off");
    assert!(cloudflared::runs(&tool).unwrap().is_empty());
    // A key turns it off.
    let off = stage(&found, &[found.bearer()], false, "");
    assert_eq!(off.status, 200, "{}", off.text());
    let applied = apply(&found, &[found.bearer()]);
    assert_eq!(applied.status, 200, "{}", applied.text());
    let now = entry(&found);
    assert_eq!(now["value"], false, "{now}");
    assert_eq!(now["state"], "off");
    assert_eq!(now["error"], Value::Null);
    let written = fs::read_to_string(settings_path(&home)).unwrap();
    assert!(written.contains("public_tunnel = false"), "{written}");
    // On again is refused, for the owner too.
    locked(&stage(&found, &page(&found), true, ""), "/public_tunnel");
    assert!(cloudflared::runs(&tool).unwrap().is_empty());
    finish(home, gateway);
}

#[test]
fn d621_nothing_is_downloaded() {
    let home = TestHome::new("d621_nothing_downloaded").unwrap();
    let root = home.root().join("github");
    fs::create_dir_all(&root).unwrap();
    github::write_config(
        &root,
        &GithubConfig {
            repo: Some("cloudflare/cloudflared".to_owned()),
            ..GithubConfig::default()
        },
    )
    .unwrap();
    let server = FakeServer::start(&fake_exe("fake-github").unwrap(), &root).unwrap();
    on_in_the_file(&home);
    let command = GatewayCommand::new(&home).env("RUNVIL_GITHUB_API_URL", server.url());
    let (gateway, found) = start_live(&home, command).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(entry(&found)["error"], LOCKED);
    // Turning it off, then on from the page: refused, with nothing fetched.
    assert_eq!(stage(&found, &page(&found), false, "").status, 200);
    assert_eq!(apply(&found, &page(&found)).status, 200);
    locked(&stage(&found, &page(&found), true, ""), "/public_tunnel");
    // The llama.cpp side may ask GitHub for its own releases.
    let asked: Vec<String> = gateway_fakes::record::requests(&root)
        .unwrap_or_default()
        .iter()
        .map(|request| request.path().to_owned())
        .filter(|path| path.contains("cloudflare"))
        .collect();
    assert!(asked.is_empty(), "the Gateway asked GitHub: {asked:?}");
    assert!(!folder(&home).exists());
    drop(server);
    finish(home, gateway);
}

#[test]
fn d621_applying_it_on_is_refused_for_the_owner_too() {
    let (home, gateway, found, tool) = start("d621_applying_it_on", false);
    // A hand edit turns it on while the Gateway runs; an edit staged on top
    // of it keeps it on, so the apply would turn it on.
    let settings = settings_path(&home);
    let written = fs::read_to_string(&settings).unwrap();
    let edited = written.replacen("[server]\n", "[server]\npublic_tunnel = true\n", 1);
    assert_ne!(edited, written, "{written}");
    fs::write(&settings, &edited).unwrap();
    let staged = stage(&found, &page(&found), true, "");
    assert_eq!(staged.status, 200, "{}", staged.text());
    for credentials in [page(&found), vec![found.bearer()]] {
        let applied = apply(&found, &credentials);
        assert_eq!(applied.status, 422, "{}", applied.text());
        let error = &applied.json().unwrap()["error"];
        assert_eq!(error["code"], "config_write_rejected", "{error}");
        assert_eq!(error["errors"][0]["message"], LOCKED, "{error}");
        assert!(!nothing_staged(&found));
    }
    assert_eq!(fs::read_to_string(&settings).unwrap(), edited);
    assert_eq!(entry(&found)["state"], "off");
    assert!(cloudflared::runs(&tool).unwrap().is_empty());
    finish(home, gateway);
}
