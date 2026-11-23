//! Milestone 14.4 (feature 37a, part 37a-e): the log level as a setting
//! (E-1.23's first half): `[server] log_level` decides how much
//! `gateway.log` records, from the start and again at each apply, unless
//! `RUST_LOG` is set, which decides instead (C-12.5). Seen from outside:
//! `gateway.log` records each request at `debug` (`GET <path> <status>`).

use std::fs;

use gateway_conformance::GatewayCommand;
use gateway_conformance::TestHome;
use gateway_conformance::discovery::{Discovery, log_path, start_live};
use serde_json::{Value, json};

use super::revisions::revised;
use super::sections::write;
use super::staging::{file, finish, get, home_with, refusal, send, start};

/// The request line `gateway.log` records at `debug` for `GET path`.
fn debug_line(path: &str) -> String {
    format!("GET {path} 200")
}

/// Whether `gateway.log` of `home` holds `text`.
fn logged(home: &TestHome, text: &str) -> bool {
    fs::read_to_string(log_path(home)).is_ok_and(|log| log.contains(text))
}

/// `GET path`, then whether the log recorded it at `debug`.
fn recorded(home: &TestHome, found: &Discovery, path: &str) -> bool {
    get(found, path);
    logged(home, &debug_line(path))
}

#[test]
fn e1_23_the_log_level_takes_effect_at_apply() {
    let (home, gateway, found) = start("e1_23_the_log_level_takes_effect_at_apply", &file(""));
    assert!(!recorded(&home, &found, "/admin/status"));
    let entry = &get(&found, "/admin/settings/server")["settings"]["log_level"];
    assert_eq!(
        entry,
        &json!({"value": "info", "default": "info", "source": "default", "applies": "apply", "changeable": true})
    );
    let answer = write(&found, "PATCH", "server", &json!({"log_level": "debug"}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!recorded(&home, &found, "/admin/system"), "staged only");
    let applied = send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    );
    assert_eq!(applied.status, 200, "{}", applied.text());
    let applied = applied.json().unwrap();
    assert_eq!(applied["reloaded"], true);
    assert_eq!(applied["restart_required"], false);
    assert!(recorded(&home, &found, "/admin/library"));
    let entry = &get(&found, "/admin/config")["settings"]["server.log_level"];
    assert_eq!(entry["value"], "debug");
    assert_eq!(entry["source"], "file");
    // Back down: requests are no longer recorded.
    let answer = write(&found, "PATCH", "server", &json!({"log_level": "warn"}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let applied = send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    );
    assert_eq!(applied.status, 200, "{}", applied.text());
    assert!(!recorded(&home, &found, "/admin/folders"));
    finish(home, gateway);
}

#[test]
fn e1_23_a_log_level_in_the_file_is_used_from_the_start() {
    let written = file("").replace("[server]\n", "[server]\nlog_level = \"debug\"\n");
    let (home, gateway, found) = start("e1_23_a_log_level_in_the_file", &written);
    assert!(recorded(&home, &found, "/admin/status"));
    finish(home, gateway);
}

#[test]
fn e1_23_c12_5_while_rust_log_is_set_it_decides_and_the_setting_is_not_changeable() {
    let written = file("").replace("[server]\n", "[server]\nlog_level = \"debug\"\n");
    let home = home_with("e1_23_c12_5_while_rust_log_is_set", &written);
    let command = GatewayCommand::new(&home).env("RUST_LOG", "info");
    let (gateway, found) = start_live(&home, command).unwrap();
    assert!(!recorded(&home, &found, "/admin/status"));
    let entry = &get(&found, "/admin/settings/server")["settings"]["log_level"];
    // RUST_LOG may come from `.env`, whose values are never shown
    // (decision 414).
    assert_eq!(
        entry,
        &json!({"value": null, "default": "info", "source": "environment", "applies": "apply", "changeable": false})
    );
    let answer = write(&found, "PATCH", "server", &json!({"log_level": "trace"}));
    let (status, code, message) = refusal(&answer);
    assert_eq!((status, code.as_str()), (422, "set_by_environment"));
    assert_eq!(
        message,
        "The log level is set by the environment variable RUST_LOG."
    );
    let errors = &answer.json().unwrap()["error"]["errors"];
    assert_eq!(errors[0]["pointer"], "/log_level");
    assert_ne!(errors[0]["hint"], Value::Null);
    // The value on disk sent back is no change.
    let answer = write(&found, "PATCH", "server", &json!({"max_request_mb": 32}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    finish(home, gateway);
}
