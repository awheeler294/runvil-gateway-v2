//! Part 37a-d: the change log (E-1.19). Each staging write, revert and
//! apply is an entry in `<home>/.runvil/config-log.jsonl`, and so is each
//! hand edit of `gateway.toml` the Gateway notices; `GET
//! /admin/config-log` answers them newest first. Seen from outside: the
//! answers and the file in the temporary home.

use std::fs;
use std::path::PathBuf;

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::http::request;
use gateway_conformance::{GatewayCommand, TestHome};
use serde_json::{Value, json};

use super::staging::{config, file, finish, get, holds, home_with, refusal, send, stage, start};

/// The change log of `home`.
fn log_file(home: &TestHome) -> PathBuf {
    settings_path(home).with_file_name("config-log.jsonl")
}

/// The log's lines as JSON, oldest first; none when there is no file.
fn lines(home: &TestHome) -> Vec<Value> {
    fs::read_to_string(log_file(home))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// The entries `GET path` answers.
fn entries(found: &Discovery, path: &str) -> Vec<Value> {
    get(found, path)["entries"].as_array().unwrap().clone()
}

/// The action of each entry.
fn actions(entries: &[Value]) -> Vec<&str> {
    entries
        .iter()
        .map(|entry| entry["action"].as_str().unwrap())
        .collect()
}

/// The configuration with `local.max_loaded_models` set to `models`.
fn with_models(found: &Discovery, models: u64) -> Value {
    let mut edited = config(found);
    edited["local"]["max_loaded_models"] = json!(models);
    edited
}

/// The revision an answer gives.
fn revision_of(answer: &gateway_conformance::http::RawResponse) -> String {
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()["revision"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// `POST path` at the revision now.
fn post(found: &Discovery, path: &str) -> gateway_conformance::http::RawResponse {
    send(found, "POST", &super::revisions::revised(found, path), None)
}

#[test]
fn e1_19_stages_reverts_and_applies_are_logged_newest_first() {
    let (home, gateway, found) = start("e1_19_logged_newest_first", &file(""));
    let first = revision_of(&stage(&found, &with_models(&found, 2)));
    let reverted = revision_of(&send(&found, "POST", "/admin/config-revert", None));
    let second = revision_of(&stage(&found, &with_models(&found, 3)));
    let applied = revision_of(&post(&found, "/admin/config-apply"));
    let all = entries(&found, "/admin/config-log");
    assert_eq!(actions(&all), ["apply", "stage", "revert", "stage"]);
    let revisions: Vec<&str> = all
        .iter()
        .map(|entry| entry["revision"].as_str().unwrap())
        .collect();
    assert_eq!(revisions, [&applied, &second, &reverted, &first]);
    for entry in &all {
        assert_eq!(
            entry["by"],
            json!({"kind": "gateway_key", "name": null, "via": "admin_api"})
        );
        assert!(entry["at"].as_str().unwrap().ends_with('Z'), "{entry}");
        // The digest that notices hand edits stays in the file.
        assert!(entry.get("file").is_none(), "{entry}");
    }
    // Each lists the change set's rows (E-1.15): the apply what it applied,
    // the revert what it dropped.
    let row = |entry: &Value| {
        let row = &entry["changes"][0];
        (
            row["path"].clone(),
            row["pending"].clone(),
            row["staged_by"]["kind"].clone(),
        )
    };
    assert_eq!(
        row(&all[0]),
        (
            json!("local.max_loaded_models"),
            json!(3),
            json!("gateway_key")
        )
    );
    assert_eq!(
        row(&all[2]),
        (
            json!("local.max_loaded_models"),
            json!(2),
            json!("gateway_key")
        )
    );
    assert_eq!(lines(&home).len(), 4);
    assert_eq!(
        actions(&entries(&found, "/admin/config-log?limit=2")),
        ["apply", "stage"]
    );
    finish(home, gateway);
}

#[test]
fn e1_19_dry_runs_refusals_and_empty_reverts_or_applies_are_not_logged() {
    let (home, gateway, found) = start("e1_19_not_logged", &file(""));
    let body = json!({"config": with_models(&found, 2)}).to_string();
    let dry = send(&found, "PUT", "/admin/config?dry_run=true", Some(&body));
    assert_eq!(dry.status, 200, "{}", dry.text());
    let stale = send(&found, "PUT", "/admin/config?revision=0", Some(&body));
    assert_eq!(stale.status, 412, "{}", stale.text());
    let mut wrong = with_models(&found, 2);
    wrong["local"]["max_loaded_models"] = json!("two");
    assert_eq!(stage(&found, &wrong).status, 422);
    assert_eq!(
        send(&found, "POST", "/admin/config-revert", None).status,
        200
    );
    assert_eq!(post(&found, "/admin/config-apply").status, 200);
    assert!(entries(&found, "/admin/config-log").is_empty());
    assert!(!log_file(&home).exists());
    finish(home, gateway);
}

#[test]
fn e1_19_a_hand_edit_is_logged_once_while_running_and_at_start() {
    let (home, gateway, found) = start("e1_19_hand_edit", &file(""));
    assert_eq!(stage(&found, &with_models(&found, 2)).status, 200);
    let settings = settings_path(&home);
    let hand = |note: &str| {
        let text = fs::read_to_string(&settings).unwrap();
        fs::write(&settings, format!("{text}# {note}\n")).unwrap();
    };
    hand("a hand edit");
    // Any configuration route notices it, once.
    get(&found, "/admin/config-dirty");
    get(&found, "/admin/config");
    let written = lines(&home);
    assert_eq!(written.len(), 2);
    let newest = &written[1];
    assert_eq!(newest["action"], "file_changed");
    assert_eq!(
        newest["by"],
        json!({"kind": "file", "name": null, "via": null})
    );
    assert_eq!(newest["changes"], json!([]));
    assert_eq!(
        newest["revision"],
        super::revisions::revision(&found).as_str()
    );
    assert_eq!(
        actions(&entries(&found, "/admin/config-log")),
        ["file_changed", "stage"]
    );
    // Edited while it was stopped: noticed at the next start.
    gateway.kill().unwrap();
    hand("edited while stopped");
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let written = lines(&home);
    assert_eq!(written.len(), 3);
    assert_eq!(written[2]["action"], "file_changed");
    assert_eq!(entries(&found, "/admin/config-log").len(), 3);
    finish(home, gateway);
}

#[test]
fn e1_19_a_limit_out_of_range_is_400_and_an_unreadable_log_500() {
    let (home, gateway, found) = start("e1_19_limit", &file(""));
    for wrong in ["0", "1001", "ten"] {
        let answer = send(
            &found,
            "GET",
            &format!("/admin/config-log?limit={wrong}"),
            None,
        );
        assert_eq!(refusal(&answer).1, "malformed_request", "{wrong}");
        let errors = answer.json().unwrap()["error"]["errors"].clone();
        assert_eq!(errors[0]["pointer"], "", "{errors}");
    }
    // Without the key: refused (this computer only, with the key or the
    // sign-in cookie, S-3.4).
    let keyless = request(found.port, "GET", "/admin/config-log", &[]).unwrap();
    assert_eq!(keyless.status, 401);
    // A log that cannot be written never blocks a change; one that cannot
    // be read is 500 config_log_error.
    fs::create_dir(log_file(&home)).unwrap();
    assert_eq!(stage(&found, &with_models(&found, 2)).status, 200);
    let answer = send(&found, "GET", "/admin/config-log", None);
    assert_eq!(
        (answer.status, refusal(&answer).1.as_str()),
        (500, "config_log_error")
    );
    finish(home, gateway);
}

#[test]
fn e1_19_no_key_and_no_variable_value_is_ever_logged() {
    const TOKEN: &str = "hf_log_marker_token_5a4b3c";
    const VALUE: &str = "log-ref-marker-8d7e6f";
    let home = home_with(
        "e1_19_no_secret",
        &file("\n[ui]\nfavorite_models = [\"${RGW_FAV}\"]\n"),
    );
    fs::write(
        settings_path(&home).with_file_name(".env"),
        format!("RGW_FAV={VALUE}\n"),
    )
    .unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let mut edited = with_models(&found, 2);
    edited["hf"]["token"] = json!(TOKEN);
    edited.as_object_mut().unwrap().remove("ui");
    assert_eq!(stage(&found, &edited).status, 200);
    assert_eq!(post(&found, "/admin/config-apply").status, 200);
    let bytes = fs::read(log_file(&home)).unwrap();
    for secret in [TOKEN, VALUE, super::staging::KEY] {
        assert!(!holds(&bytes, secret), "{secret} in the change log");
    }
    let all = entries(&found, "/admin/config-log");
    let token = all[0]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["path"] == "hf.token")
        .unwrap();
    assert_eq!(token["pending"], "***");
    let favorites = all[0]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["path"] == "ui.favorite_models")
        .unwrap();
    assert_eq!(favorites["running"], json!(["${RGW_FAV}"]));
    finish(home, gateway);
}

#[test]
fn e1_19_a_hand_edit_before_any_entry_is_logged() {
    let (home, gateway, found) = start("e1_19_hand_edit_first", &file(""));
    assert!(!log_file(&home).exists());
    let settings = settings_path(&home);
    let text = fs::read_to_string(&settings).unwrap();
    fs::write(&settings, format!("{text}# the first change, by hand\n")).unwrap();
    get(&found, "/admin/config-dirty");
    let written = lines(&home);
    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["action"], "file_changed");
    finish(home, gateway);
}
