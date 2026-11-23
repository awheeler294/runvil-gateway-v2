//! Part 37a-c: dry runs (E-1.4), the change set with who staged each
//! change (E-1.15) and the apply after a hand edit (E-1.3). Seen from
//! outside: the answers and the files in the temporary home.

use std::fmt::Write as _;
use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::http::{RawResponse, exchange, request};
use serde_json::{Value, json};

use super::revisions::revision;
use super::staging::{
    config, dirty, file, files, finish, get, holds, next, refusal, revised, send, stage, start,
};

/// `{"config": config}` as text.
fn body(config: &Value) -> String {
    json!({ "config": config }).to_string()
}

/// `PUT path` with `config`, sent with the key.
fn put(found: &Discovery, path: &str, config: &Value) -> RawResponse {
    send(found, "PUT", path, Some(&body(config)))
}

/// The sign-in cookie `/auth` sets, as a `Cookie` header.
fn cookie(found: &Discovery) -> String {
    let path = format!("/auth?key={}", found.api_key);
    let answer = request(found.port, "GET", &path, &[]).unwrap();
    assert_eq!(answer.status, 302);
    let set = answer.header("set-cookie").unwrap();
    format!("Cookie: {}", set.split(';').next().unwrap())
}

/// `PUT /admin/config` with `config` at the revision now, from the page
/// (the sign-in cookie).
fn stage_from_page(found: &Discovery, config: &Value) -> RawResponse {
    let port = found.port;
    let sent = body(config);
    let mut text = format!(
        "PUT {} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\nSec-Fetch-Site: same-origin\r\n",
        revised(found, "/admin/config"),
        cookie(found)
    );
    write!(
        text,
        "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{sent}",
        sent.len()
    )
    .unwrap();
    exchange(port, &text).unwrap()
}

/// `config` with `local.max_loaded_models` set to `models`.
fn with_models(found: &Discovery, models: u64) -> Value {
    let mut edited = config(found);
    edited["local"]["max_loaded_models"] = json!(models);
    edited
}

/// The rows of `answer`'s `changes`: path, who staged it, restart, key.
fn rows(answer: &Value) -> Vec<(String, Value, Value, Value)> {
    answer["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["path"].as_str().unwrap().to_owned(),
                row["staged_by"]["kind"].clone(),
                row["restart_required"].clone(),
                row["needs_secret"].clone(),
            )
        })
        .collect()
}

fn row(path: &str, by: &str, restart: bool) -> (String, Value, Value, Value) {
    (path.to_owned(), json!(by), json!(restart), json!(false))
}

#[test]
fn e1_4_a_dry_run_stages_nothing_needs_no_revision_and_checks_one() {
    let (home, gateway, found) = start("e1_4_a_dry_run_stages_nothing", &file(""));
    let now = revision(&found);
    let mut edited = with_models(&found, 2);
    edited["stt"] = json!({"window_seconds": 20});
    // No revision is needed.
    let answer = put(&found, "/admin/config?dry_run=true", &edited);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = answer.json().unwrap();
    assert_eq!(answer["dry_run"], true);
    assert_eq!(answer["revision"], now.as_str());
    assert_eq!(answer["restart_required"], true);
    assert_eq!(
        rows(&answer),
        [
            row("local.max_loaded_models", "gateway_key", false),
            row("stt.window_seconds", "gateway_key", true)
        ]
    );
    assert_eq!(
        answer["changes"][0],
        json!({"path": "local.max_loaded_models", "running": 1, "pending": 2,
               "applies": "next_load", "restart_required": false, "needs_secret": false,
               "staged_by": {"kind": "gateway_key", "name": null, "via": "admin_api"}})
    );
    // Nothing staged, the revision unchanged.
    assert!(!dirty(&found) && !next(&home).exists());
    assert_eq!(revision(&found), now);
    // A revision sent is checked: the current one goes ahead, a stale one
    // is 412.
    let current = format!("/admin/config?dry_run=true&revision={now}");
    assert_eq!(put(&found, &current, &edited).status, 200);
    let stale = put(&found, "/admin/config?dry_run=true&revision=0ld", &edited);
    let (status, code, _) = refusal(&stale);
    assert_eq!((status, code.as_str()), (412, "config_revision_stale"));
    // `dry_run` is true or false; false is a real write and needs one.
    let (status, code, _) = refusal(&put(&found, "/admin/config?dry_run=yes", &edited));
    assert_eq!((status, code.as_str()), (400, "malformed_request"));
    let (status, code, _) = refusal(&put(&found, "/admin/config?dry_run=false", &edited));
    assert_eq!((status, code.as_str()), (428, "config_revision_required"));
    assert!(!dirty(&found) && !next(&home).exists());
    finish(home, gateway);
}

#[test]
fn e1_4_a_dry_run_is_refused_exactly_as_the_real_write() {
    let (home, gateway, found) = start("e1_4_a_dry_run_is_refused", &file(""));
    let mut edited = with_models(&found, 2);
    edited["timeouts"] = json!({"load_stall_seconds": 0});
    let dry = put(&found, "/admin/config?dry_run=true", &edited);
    let real = put(&found, &revised(&found, "/admin/config"), &edited);
    assert_eq!(dry.status, 422, "{}", dry.text());
    assert_eq!(real.status, 422, "{}", real.text());
    let error = |answer: &RawResponse| answer.json().unwrap()["error"].clone();
    assert_eq!(error(&dry), error(&real));
    assert_eq!(error(&dry)["code"], "config_write_rejected");
    assert!(
        error(&dry)["errors"]
            .as_array()
            .is_some_and(|list| !list.is_empty())
    );
    assert!(!dirty(&found) && !next(&home).exists());
    finish(home, gateway);
}

#[test]
fn e1_4_a_dry_run_with_a_typed_key_writes_no_file_and_shows_stars() {
    const MARKER: &str = "hf_dry_run_marker_token_0001";
    let (home, gateway, found) = start("e1_4_a_dry_run_with_a_typed_key", &file(""));
    let settings = settings_path(&home);
    let written = fs::read(&settings).unwrap();
    let mut edited = config(&found);
    edited["hf"]["token"] = json!(MARKER);
    let answer = put(&found, "/admin/config?dry_run=true", &edited);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!answer.text().contains(MARKER));
    let answer = answer.json().unwrap();
    let token = answer["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["path"] == "hf.token")
        .unwrap();
    assert_eq!(
        (&token["running"], &token["pending"], &token["secret"]),
        (&Value::Null, &json!("***"), &json!(true))
    );
    // No settings file was made or changed (no key file either).
    assert_eq!(fs::read(&settings).unwrap(), written);
    for name in [
        "secret.key",
        "gateway.secrets.toml",
        "gateway.secrets.toml.next",
        "gateway.toml.next",
        "gateway.toml.next.base",
    ] {
        assert!(!settings.with_file_name(name).exists(), "{name}");
    }
    gateway.kill().unwrap();
    for (path, bytes) in files(home.root()) {
        assert!(!holds(&bytes, MARKER), "the key is in {}", path.display());
    }
    home.remove().unwrap();
}

#[test]
fn e1_15_the_review_names_who_staged_each_change() {
    let (home, gateway, found) = start("e1_15_the_review_names_who_staged", &file(""));
    let edited = with_models(&found, 2);
    assert_eq!(stage(&found, &edited).status, 200);
    let mut more = edited.clone();
    more["stt"] = json!({"window_seconds": 20});
    let staged = stage_from_page(&found, &more);
    assert_eq!(staged.status, 200, "{}", staged.text());
    let pending = get(&found, "/admin/config-pending");
    assert_eq!(pending["file_changed_since_staged"], false);
    assert_eq!(
        rows(&pending),
        [
            row("local.max_loaded_models", "gateway_key", false),
            row("stt.window_seconds", "page", true)
        ]
    );
    // Staged again unchanged by the key: no one changes, nor the revision.
    let now = revision(&found);
    assert_eq!(stage(&found, &more).status, 200);
    assert_eq!(revision(&found), now);
    assert_eq!(rows(&get(&found, "/admin/config-pending"))[1].1, "page");
    finish(home, gateway);
}

#[test]
fn e1_3_after_a_hand_edit_the_review_says_so_and_the_apply_is_409() {
    let (home, gateway, found) = start("e1_3_after_a_hand_edit", &file(""));
    assert_eq!(stage(&found, &with_models(&found, 2)).status, 200);
    let settings = settings_path(&home);
    let hand = format!("{}# the owner's hand edit\n", file(""));
    fs::write(&settings, &hand).unwrap();
    assert_eq!(
        get(&found, "/admin/config-pending")["file_changed_since_staged"],
        true
    );
    let staged = fs::read_to_string(next(&home)).unwrap();
    let answer = send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    );
    let (status, code, message) = refusal(&answer);
    assert_eq!((status, code.as_str()), (409, "config_file_changed"));
    assert_eq!(
        message,
        "gateway.toml was changed by hand after these changes were staged: stage them again or revert them."
    );
    assert_eq!(
        answer.json().unwrap()["error"]["type"],
        "invalid_request_error"
    );
    // Nothing is written; the edit stays staged.
    assert_eq!(fs::read_to_string(&settings).unwrap(), hand);
    assert_eq!(fs::read_to_string(next(&home)).unwrap(), staged);
    // Staged again, it is made from the file as it is now.
    assert_eq!(stage(&found, &with_models(&found, 2)).status, 200);
    assert_eq!(
        get(&found, "/admin/config-pending")["file_changed_since_staged"],
        false
    );
    finish(home, gateway);
}
