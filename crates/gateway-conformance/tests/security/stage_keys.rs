//! What a key with the `stage` scope may stage, from outside (E-3.5, E-3.6,
//! S-16.27, E-1.15, E-1.19): it never sends a key, through any
//! configuration write or the endpoint routes, and the key text it tried
//! is in no file of the Gateway's; it connects a provider with the key
//! `missing`, which the review marks `needs_secret`; it reverts only when
//! every staged change is its own; and the change log names it, and the
//! named keys made and revoked, never showing a key.

use std::fs;
use std::path::Path;

use gateway_conformance::discovery::Discovery;
use serde_json::{Value, json};

use super::scopes::{call, config, create, dirty, key_with, with_models};
use super::tests::{finish, start};

/// Key text a stage key tries to send.
const TRIED: &str = "sk-staged-by-an-agent-0123456789";

/// E-3.5's refusal.
const KEYS_REFUSED: &str =
    "Keys can't be sent with this API key: the owner enters keys on the Settings page.";

/// Every file under `folder` that holds `text`.
fn holding(folder: &Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(holding(&path, text));
        } else if fs::read(&path)
            .unwrap_or_default()
            .windows(text.len())
            .any(|window| window == text.as_bytes())
        {
            found.push(path.display().to_string());
        }
    }
    found
}

/// The revision now, as a query.
fn at_revision(found: &Discovery, path: &str) -> String {
    format!("{path}?revision={}", config(found).0)
}

/// The change log's entries, newest first.
fn log(found: &Discovery) -> Vec<Value> {
    let answer = call(found, &found.bearer(), "GET", "/admin/config-log", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()["entries"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn e3_5_e1_18_a_stage_key_can_never_send_a_key() {
    let (home, gateway, found) = start("e3_5_a_stage_key_sends_no_key");
    let stage = key_with(&found, "agent", "stage");
    let read = key_with(&found, "reader", "read");
    let (_, current) = config(&found);
    let mut with_token = current.clone();
    with_token["hf"]["token"] = json!(TRIED);
    let whole = json!({"config": with_token});
    let tries = [
        (
            &stage,
            "PUT",
            at_revision(&found, "/admin/config"),
            whole.clone(),
            "/config/hf/token",
        ),
        (
            &read,
            "PUT",
            "/admin/config?dry_run=true".to_owned(),
            whole,
            "/config/hf/token",
        ),
        (
            &stage,
            "PATCH",
            at_revision(&found, "/admin/settings/hf"),
            json!({"token": TRIED}),
            "/token",
        ),
        (
            &stage,
            "PATCH",
            at_revision(&found, "/admin/settings/tools.web_search"),
            json!({"api_key": TRIED}),
            "/api_key",
        ),
        (
            &stage,
            "POST",
            at_revision(&found, "/admin/endpoints/openai"),
            json!({"api_key": TRIED, "models": [{"upstream": "gpt-x", "context": 8192}]}),
            "/api_key",
        ),
    ];
    for (key, method, path, body, pointer) in tries {
        let answer = call(&found, key, method, &path, Some(&body));
        assert_eq!(answer.status, 403, "{method} {path}: {}", answer.text());
        let error = &answer.json().unwrap()["error"];
        assert_eq!(error["code"], "api_key_scope_refused", "{path}");
        assert_eq!(error["type"], "authentication_error", "{path}");
        assert_eq!(error["message"], KEYS_REFUSED, "{path}");
        assert_eq!(error["errors"][0]["pointer"], pointer, "{path}");
    }
    // The secret routes are admin only.
    let path = at_revision(&found, "/admin/secrets/hf.token");
    let answer = call(&found, &stage, "PUT", &path, Some(&json!({"value": TRIED})));
    assert_eq!(answer.status, 403);
    // Nothing staged; the key text is in no file: not the settings, the
    // staged files, the change log nor the Gateway's own log.
    assert!(!dirty(&found));
    assert!(log(&found).iter().all(|entry| entry["action"] != "stage"));
    let found_in = holding(&home.home(), TRIED);
    assert!(found_in.is_empty(), "{found_in:?}");
    finish(home, gateway);
}

#[test]
fn s16_27_e3_5_e1_15_a_stage_key_connects_a_provider_without_its_key() {
    let (home, gateway, found) = start("s16_27_a_stage_key_connects");
    let stage = key_with(&found, "agent", "stage");
    let body = json!({"models": [{"upstream": "gpt-x", "context": 8192}]});
    let path = at_revision(&found, "/admin/endpoints/openai");
    let answer = call(&found, &stage, "POST", &path, Some(&body));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["endpoint"]["status"], "missing");
    // With the Gateway's key, the same is still S-16.27's 400.
    let other = at_revision(&found, "/admin/endpoints/groq");
    let refused = call(&found, &found.bearer(), "POST", &other, Some(&body));
    assert_eq!(refused.status, 400, "{}", refused.text());
    // The review: the connection needs a key; who staged it.
    let pending = call(
        &found,
        &found.bearer(),
        "GET",
        "/admin/config-pending",
        None,
    );
    let pending = pending.json().unwrap();
    let rows = pending["changes"].as_array().unwrap();
    let by = json!({"kind": "named_key", "name": "agent", "via": "admin_api"});
    let connection: Vec<&Value> = rows
        .iter()
        .filter(|row| row["path"].as_str().unwrap().starts_with("endpoint.openai"))
        .collect();
    assert!(!connection.is_empty(), "{pending}");
    for row in connection {
        assert_eq!(row["needs_secret"], true, "{row}");
        assert_eq!(row["staged_by"], by, "{row}");
    }
    let model = rows
        .iter()
        .find(|row| row["path"].as_str().unwrap().starts_with("model."))
        .unwrap();
    assert_eq!(model["needs_secret"], false, "{model}");
    // The change log names the key.
    assert_eq!(log(&found)[0]["by"], by);
    finish(home, gateway);
}

#[test]
fn e3_6_e1_16_a_stage_key_reverts_only_its_own_changes() {
    let (home, gateway, found) = start("e3_6_a_stage_key_reverts_its_own");
    let stage = key_with(&found, "agent", "stage");
    let (revision, current) = config(&found);
    let write = format!("/admin/config?revision={revision}");
    let answer = call(
        &found,
        &stage,
        "PUT",
        &write,
        Some(&with_models(&current, 3)),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let reverted = call(&found, &stage, "POST", "/admin/config-revert", None);
    assert_eq!(reverted.status, 200, "{}", reverted.text());
    assert!(
        !reverted.json().unwrap()["reverted"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(!dirty(&found));
    // The owner stages one change, the agent another: the agent may not
    // revert.
    let mut owners = current.clone();
    owners["local"]["max_queue"] = json!(7);
    let write = at_revision(&found, "/admin/config");
    let answer = call(
        &found,
        &found.bearer(),
        "PUT",
        &write,
        Some(&json!({"config": owners})),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let (revision, _) = config(&found);
    let pending = call(
        &found,
        &found.bearer(),
        "GET",
        "/admin/config-pending",
        None,
    );
    let mut both = pending.json().unwrap()["config"].clone();
    both["local"]["max_loaded_models"] = json!(3);
    let write = format!("/admin/config?revision={revision}");
    let answer = call(
        &found,
        &stage,
        "PUT",
        &write,
        Some(&json!({"config": both})),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let refused = call(&found, &stage, "POST", "/admin/config-revert", None);
    assert_eq!(refused.status, 409, "{}", refused.text());
    let error = &refused.json().unwrap()["error"];
    assert_eq!(error["code"], "config_staged_by_others");
    assert_eq!(error["type"], "invalid_request_error");
    assert_eq!(
        error["message"],
        "Some staged changes were made by someone else: ask the owner to review or revert them."
    );
    assert!(dirty(&found));
    // The owner may.
    let reverted = call(
        &found,
        &found.bearer(),
        "POST",
        "/admin/config-revert",
        None,
    );
    assert_eq!(reverted.status, 200, "{}", reverted.text());
    assert!(!dirty(&found));
    finish(home, gateway);
}

#[test]
fn e1_19_e1_17_named_keys_made_and_revoked_are_in_the_change_log() {
    let (home, gateway, found) = start("e1_19_named_keys_in_the_log");
    let made = create(&found, &json!({"name": "helper", "scope": "admin"}));
    let made = made.json().unwrap();
    let key = made["key"].as_str().unwrap().to_owned();
    let helper = format!("Authorization: Bearer {key}");
    // The admin key makes and revokes another.
    let other = call(
        &found,
        &helper,
        "POST",
        "/admin/api-keys",
        Some(&json!({"name": "script", "scope": "read"})),
    );
    assert_eq!(other.status, 201, "{}", other.text());
    let other = other.json().unwrap();
    let path = format!("/admin/api-keys/{}", other["id"].as_str().unwrap());
    let revoked = call(&found, &helper, "DELETE", &path, None);
    assert_eq!(revoked.status, 200);
    let entries = log(&found);
    assert_eq!(entries.len(), 3, "{entries:?}");
    let gateway_key = json!({"kind": "gateway_key", "name": null, "via": "admin_api"});
    let helper_by = json!({"kind": "named_key", "name": "helper", "via": "admin_api"});
    let expected = [
        ("api_key_revoke", &other, "read", &helper_by),
        ("api_key_create", &other, "read", &helper_by),
        ("api_key_create", &made, "admin", &gateway_key),
    ];
    for (entry, (action, key_made, scope, by)) in entries.iter().zip(expected) {
        assert_eq!(entry["action"], action, "{entry}");
        assert_eq!(entry["id"], key_made["id"], "{entry}");
        assert_eq!(entry["name"], key_made["name"], "{entry}");
        assert_eq!(entry["scope"], scope, "{entry}");
        assert_eq!(&entry["by"], by, "{entry}");
        assert_eq!(entry["changes"], json!([]), "{entry}");
        assert!(entry["revision"].is_string(), "{entry}");
    }
    // No key in the log.
    let digits = key.strip_prefix("rvgw-").unwrap();
    let in_files = holding(&home.home(), digits);
    assert!(in_files.is_empty(), "{in_files:?}");
    let other_digits = other["key"]
        .as_str()
        .unwrap()
        .strip_prefix("rvgw-")
        .unwrap();
    assert!(holding(&home.home(), other_digits).is_empty());
    finish(home, gateway);
}
