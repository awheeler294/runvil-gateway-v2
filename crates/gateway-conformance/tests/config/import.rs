//! Part 37a-d: export and import (E-1.21). The export is `GET
//! /admin/config`'s `config`, which never holds a secret; the import is
//! `PUT /admin/config?import=true`: a staging write (revision, dry run,
//! the reference rule of decision 406) that stages a key it cannot keep
//! without a value and keeps the settings only a hand edit changes as they
//! are on disk. Seen from outside: the answers and the files in the
//! temporary home.

use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::http::RawResponse;
use serde_json::{Value, json};

use super::revisions::revised;
use super::staging::{KEY, config, dirty, file, finish, holds, next, refusal, send, start};

/// An export from another computer: its own address, a connection whose
/// key and header it held as `"***"`, and a Hugging Face token.
fn export(found: &Discovery) -> Value {
    let mut config = config(found);
    config["server"]["bind"] = json!("127.0.0.1:4242");
    config["local"]["max_loaded_models"] = json!(2);
    config["hf"]["token"] = json!("***");
    config["endpoint"] = json!([{
        "id": "custom", "protocol": "openai",
        "base_url": "https://custom.example/v1", "api_key": "***",
        "headers": {"X-Team": "***"}
    }]);
    config
}

/// `PUT /admin/config` with `query` and `config`.
fn put(found: &Discovery, query: &str, config: &Value) -> RawResponse {
    let body = json!({"config": config}).to_string();
    send(found, "PUT", &format!("/admin/config{query}"), Some(&body))
}

#[test]
fn e1_21_the_export_holds_no_secret() {
    const TOKEN: &str = "hf_export_marker_token_7c6d";
    let (home, gateway, found) = start("e1_21_export", &file(&format!("token = \"{TOKEN}\"\n")));
    let text = config(&found).to_string();
    for secret in [TOKEN, KEY] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert_eq!(config(&found)["hf"]["token"], "***");
    finish(home, gateway);
}

#[test]
fn e1_21_an_import_stages_missing_keys_without_a_value_and_keeps_hand_edit_settings() {
    let (home, gateway, found) = start("e1_21_import", &file(""));
    let sent = export(&found);
    // A normal write refuses the "***" it cannot keep and the address.
    let normal = send(
        &found,
        "PUT",
        &revised(&found, "/admin/config"),
        Some(&json!({"config": sent}).to_string()),
    );
    assert_eq!(refusal(&normal).0, 422, "{}", normal.text());
    let answer = send(
        &found,
        "PUT",
        &format!("{}&import=true", revised(&found, "/admin/config")),
        Some(&json!({"config": sent}).to_string()),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(
        body["secrets_missing"],
        json!([
            "hf.token",
            "endpoint.custom.api_key",
            "endpoint.custom.headers.X-Team"
        ])
    );
    assert_eq!(body["kept_from_disk"], json!(["server.bind"]));
    assert!(body["revision"].is_string(), "{body}");
    assert!(body["staged"].is_array(), "{body}");
    let staged = fs::read(next(&home)).unwrap();
    assert!(!holds(&staged, "***"));
    assert!(!holds(&staged, "4242"));
    assert!(holds(&staged, "custom.example"));
    // The key on disk is kept as written; the address too.
    assert!(holds(&staged, KEY));
    assert!(holds(&staged, "bind = \"127.0.0.1:0\""));
    // The import is a staging write: logged as one (E-1.19).
    let log = fs::read_to_string(settings_path(&home).with_file_name("config-log.jsonl")).unwrap();
    assert!(log.contains("\"action\":\"stage\""), "{log}");
    finish(home, gateway);
}

#[test]
fn e1_21_an_import_needs_the_revision_and_can_be_a_dry_run() {
    let (home, gateway, found) = start("e1_21_import_revision", &file(""));
    let sent = export(&found);
    assert_eq!(refusal(&put(&found, "?import=true", &sent)).0, 428);
    let tried = put(&found, "?import=true&dry_run=true", &sent);
    assert_eq!(tried.status, 200, "{}", tried.text());
    let body = tried.json().unwrap();
    assert_eq!(body["dry_run"], true);
    assert_eq!(body["kept_from_disk"], json!(["server.bind"]));
    assert_eq!(body["secrets_missing"].as_array().unwrap().len(), 3);
    assert!(!dirty(&found));
    let wrong = put(&found, "?import=yes&dry_run=true", &sent);
    assert_eq!(refusal(&wrong).1, "malformed_request");
    // A normal write's answer has neither list.
    let mut edit = config(&found);
    edit["local"]["max_loaded_models"] = json!(2);
    let normal = send(
        &found,
        "PUT",
        &revised(&found, "/admin/config"),
        Some(&json!({"config": edit}).to_string()),
    );
    let body = normal.json().unwrap();
    assert!(body.get("secrets_missing").is_none(), "{body}");
    assert!(body.get("kept_from_disk").is_none(), "{body}");
    finish(home, gateway);
}

#[test]
fn e1_21_decision_406_an_import_may_not_add_a_reference() {
    let (home, gateway, found) = start("e1_21_import_reference", &file(""));
    let mut sent = export(&found);
    sent["ui"] = json!({"favorite_models": ["${RGW_IMPORTED}"]});
    let answer = send(
        &found,
        "PUT",
        &format!("{}&import=true", revised(&found, "/admin/config")),
        Some(&json!({"config": sent}).to_string()),
    );
    let (status, code, _) = refusal(&answer);
    assert_eq!((status, code.as_str()), (422, "config_write_rejected"));
    assert!(!dirty(&found));
    finish(home, gateway);
}
