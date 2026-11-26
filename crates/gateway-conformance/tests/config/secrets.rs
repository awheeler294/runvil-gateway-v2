//! Milestone 16.12 (feature 29a, part 29a-2 d): every key in one place,
//! `/admin/secrets` (E-1.14): each secret's state as it will be once
//! applied, never its value (S-2.12), set or cleared on the same staged
//! change as the other routes, with the revision and the dry run (E-1.2,
//! E-1.4); a `${NAME}` reference refused unless it is already there
//! (decision 477); `HF_TOKEN` deciding the token (S-17.8); a key set here
//! applied and sent exactly as typed (S-2.13, decision 486); no value in
//! any answer, file, log line or change-log entry (S-3.15); and every
//! route refusing another website (S-3.18).

use std::fs;

use gateway_conformance::discovery::{Discovery, log_path, start_live};
use gateway_conformance::http::{RawResponse, post};
use gateway_conformance::{GatewayCommand, RunningGateway, TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::provider::{self, ProviderConfig};
use gateway_fakes::record;
use serde_json::{Value, json};

use super::aliases::at_revision;
use super::online_models::refused_from_elsewhere;
use super::revisions::revised;
use super::staging::{dirty, file, files, finish, get, holds, home_with, next, refusal, send};

/// The connection's key, written in the file.
pub(super) const KEY: &str = "sk-ant-secrets-file-5150";

/// The web search's key, written in the file.
pub(super) const SEARCH: &str = "search-file-key-3131";

/// What the variable `NAMED_KEY` holds.
pub(super) const NAMED: &str = "named-env-key-4242";

/// A key sent to the routes.
pub(super) const NEW_KEY: &str = "sk-ant-typed-key-9876";

/// A token sent to the routes.
pub(super) const TOKEN: &str = "hf_typed_token_0007";

/// The settings file: the web search with its key, connection `claude`
/// at `address` with its key and a model, and connection `named` whose
/// key is `${NAMED_KEY}`.
pub(super) fn written(address: &str) -> String {
    file(&format!(
        "\n[tools.web_search]\nprovider = \"brave\"\napi_key = \"{SEARCH}\"\n\n\
         [[endpoint]]\nid = \"claude\"\nprotocol = \"anthropic\"\nbase_url = \"{address}\"\n\
         api_key = \"{KEY}\"\n\n\
         [[endpoint]]\nid = \"named\"\nbase_url = \"https://named.example/v1\"\n\
         api_key = \"${{NAMED_KEY}}\"\n\n\
         [[model]]\nname = \"claude/sonnet\"\nupstream = \"sonnet-up\"\ncontext = 200000\n\
         endpoints = [\"claude\"]\n"
    ))
}

/// A Gateway for `test` with the settings file `settings` and the variables
/// `vars` (`NAMED_KEY` always).
pub(super) fn start_with(
    test: &str,
    settings: &str,
    vars: &[(&str, &str)],
) -> (TestHome, RunningGateway, Discovery) {
    let home = home_with(test, settings);
    let mut command = GatewayCommand::new(&home).env("NAMED_KEY", NAMED);
    for (name, value) in vars {
        command = command.env(name, value);
    }
    let (gateway, found) = start_live(&home, command).unwrap();
    (home, gateway, found)
}

/// `method /admin/secrets/{name}` at the revision now, with `query` and
/// `body`.
pub(super) fn write(
    found: &Discovery,
    method: &str,
    name: &str,
    query: &str,
    body: Option<&Value>,
) -> RawResponse {
    at_revision(
        found,
        method,
        &format!("/admin/secrets/{name}"),
        query,
        body,
    )
}

/// The secret `name` in `GET /admin/secrets`.
pub(super) fn listed(found: &Discovery, name: &str) -> Value {
    get(found, "/admin/secrets")["secrets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|secret| secret["name"] == name)
        .cloned()
        .unwrap_or(Value::Null)
}

/// Whether any file in the home, or any of `answers`, holds one of
/// `values`.
pub(super) fn anywhere(home: &TestHome, answers: &[&str], values: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for value in values {
        for (path, bytes) in files(home.root()) {
            if holds(&bytes, value) {
                found.push(format!("{value} in {}", path.display()));
            }
        }
        for answer in answers {
            if answer.contains(value) {
                found.push(format!("{value} in an answer"));
            }
        }
    }
    found
}

#[test]
fn e1_14_e1_1_s2_12_every_secret_is_listed_with_its_state_never_its_value() {
    let (home, gateway, found) = start_with(
        "e1_14_e1_1_every_secret_is_listed",
        &written("https://api.anthropic.com/v1"),
        &[],
    );
    let answer = send(&found, "GET", "/admin/secrets", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let text = answer.text();
    for value in [KEY, SEARCH, NAMED, super::staging::KEY] {
        assert!(!text.contains(value), "{value}: {text}");
    }
    let body = answer.json().unwrap();
    let revision = body["revision"].as_str().unwrap();
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    let secret = |name: &str, hint: &str, variable: Value, used_by: Value, changeable: bool| {
        json!({"name": name, "status": "set", "hint": hint, "variable": variable,
               "used_by": used_by, "changeable": changeable, "pending": null})
    };
    assert_eq!(
        body["secrets"],
        json!([
            secret("server.api_key", "sta\u{2026}6789", Value::Null, json!(["server"]), false),
            secret("endpoint.claude.api_key", "sk-\u{2026}5150", Value::Null,
                   json!(["claude/sonnet"]), true),
            secret("endpoint.named.api_key", "nam\u{2026}4242", json!("NAMED_KEY"), json!([]), true),
            secret("tools.web_search.api_key", "sea\u{2026}3131", Value::Null,
                   json!(["web_search"]), true),
            {"name": "hf.token", "status": "missing", "hint": null, "variable": null,
             "used_by": ["hf"], "changeable": true, "pending": null},
        ])
    );
    finish(home, gateway);
}

#[test]
fn e1_14_e1_6_e1_4_e1_2_s3_15_a_put_stages_a_key_and_a_delete_clears_it() {
    let (home, gateway, found) = start_with(
        "e1_14_e1_6_a_put_stages_a_key",
        &written("https://api.anthropic.com/v1"),
        &[],
    );
    let name = "endpoint.claude.api_key";
    let sent = json!({"value": NEW_KEY});
    // The revision (E-1.2).
    let path = format!("/admin/secrets/{name}");
    let answer = send(&found, "PUT", &path, Some(&sent.to_string()));
    assert_eq!(refusal(&answer).1, "config_revision_required");
    let answer = send(&found, "DELETE", &format!("{path}?revision=stale"), None);
    assert_eq!(refusal(&answer).1, "config_revision_stale");
    // A dry run stages nothing and shows no key (E-1.4).
    let answer = write(&found, "PUT", name, "dry_run=true", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let dry = answer.text();
    assert_eq!(answer.json().unwrap()["dry_run"], true);
    assert!(!dirty(&found));
    // A new key: staged encrypted, never in the staged file.
    let answer = write(&found, "PUT", name, "", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let put = answer.text();
    let body = answer.json().unwrap();
    assert_eq!(body["staged"].as_array().unwrap().len(), 2, "{body}");
    assert!(body["revision"].is_string());
    let expected = json!({"name": name, "status": "set", "hint": "sk-\u{2026}9876",
                          "variable": null, "used_by": ["claude/sonnet"], "changeable": true,
                          "pending": "changed"});
    assert_eq!(body["secret"], expected);
    assert_eq!(listed(&found, name), expected);
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(
        !staged.contains(KEY) && staged.contains("id = \"claude\""),
        "{staged}"
    );
    // `"***"` keeps it; the token, trimmed as S-17.8 says, joins the same
    // change.
    let answer = write(&found, "PUT", name, "", Some(&json!({"value": "***"})));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["secret"]["hint"], "sk-\u{2026}9876");
    let sent = json!({"value": format!(" '{TOKEN}' ")});
    let answer = write(&found, "PUT", "hf.token", "", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let token = answer.json().unwrap()["secret"].clone();
    assert_eq!(
        (&token["status"], &token["hint"], &token["pending"]),
        (&json!("set"), &json!("hf_\u{2026}0007"), &json!("added"))
    );
    // Clearing: the web search's key and the reference both go.
    let answer = write(&found, "DELETE", "tools.web_search.api_key", "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let search = answer.json().unwrap()["secret"].clone();
    assert_eq!(
        (&search["status"], &search["pending"]),
        (&json!("missing"), &json!("removed"))
    );
    let answer = write(&found, "DELETE", "endpoint.named.api_key", "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let named = answer.json().unwrap()["secret"].clone();
    assert_eq!(
        (&named["status"], &named["variable"], &named["pending"]),
        (&json!("missing"), &Value::Null, &json!("removed"))
    );
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(
        !staged.contains("NAMED_KEY") && !staged.contains(SEARCH),
        "{staged}"
    );
    // One change set, reviewed together (S-2.8).
    let review = send(&found, "GET", "/admin/config-pending", None);
    let paths: Vec<String> = review.json().unwrap()["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| row["path"].as_str().map(str::to_owned))
        .collect();
    for path in [
        name,
        "hf.token",
        "tools.web_search.api_key",
        "endpoint.named.api_key",
    ] {
        assert!(paths.iter().any(|row| row == path), "{path}: {paths:?}");
    }
    // No value in any answer, file of the home (logs, change log and
    // staged keys included) or the change log route (S-2.12, S-3.15).
    let change_log = send(&found, "GET", "/admin/config-log", None).text();
    assert!(change_log.contains(name), "{change_log}");
    let review = review.text();
    let list = send(&found, "GET", "/admin/secrets", None).text();
    let answers = [dry.as_str(), put.as_str(), &review, &change_log, &list];
    let leaks = anywhere(&home, &answers, &[NEW_KEY, TOKEN, NAMED]);
    assert!(leaks.is_empty(), "{leaks:?}");
    finish(home, gateway);
}

#[test]
fn e1_14_s2_9_s2_13_d486_a_key_set_here_is_applied_and_sent_exactly_as_typed() {
    let probe = TestHome::new("e1_14_s2_9_key_applied_provider").unwrap();
    let root = probe.root().join("provider");
    fs::create_dir_all(&root).unwrap();
    provider::write_config(&root, &ProviderConfig::default()).unwrap();
    let fake = FakeServer::start(&fake_exe("fake-provider").unwrap(), &root).unwrap();
    let address = format!("{}/v1", fake.url());
    let (home, gateway, found) = start_with("e1_14_s2_9_key_applied", &written(&address), &[]);
    // `$$` is part of the key as typed (decision 486).
    let typed = "sk-ant-$$typed-1234";
    let sent = json!({"value": typed});
    let answer = write(&found, "PUT", "endpoint.claude.api_key", "", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let after = listed(&found, "endpoint.claude.api_key");
    assert_eq!(
        (&after["hint"], &after["pending"]),
        (&json!("sk-\u{2026}1234"), &Value::Null)
    );
    let chat = json!({"model": "claude/sonnet", "messages": [{"role": "user", "content": "hi"}]});
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &chat.to_string(),
    )
    .unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    let sent = record::requests(&root).unwrap();
    assert_eq!(sent.last().unwrap().header("x-api-key"), Some(typed));
    // Saved encrypted: no file of the home holds it, the log included.
    let log = fs::read_to_string(log_path(&home)).unwrap_or_default();
    assert!(!log.contains(typed), "{log}");
    let leaks = anywhere(&home, &[], &[typed, "typed-1234"]);
    assert!(leaks.is_empty(), "{leaks:?}");
    finish(home, gateway);
    fake.stop().unwrap();
    probe.remove().unwrap();
}

#[test]
fn s3_18_e1_14_every_secret_route_refuses_another_website() {
    let (home, gateway, found) = start_with(
        "s3_18_e1_14_every_secret_route_refuses",
        &written("https://api.anthropic.com/v1"),
        &[],
    );
    refused_from_elsewhere(
        &found,
        &[
            ("GET", "/admin/secrets", None),
            (
                "PUT",
                "/admin/secrets/endpoint.claude.api_key",
                Some(r#"{"value": "sk-from-elsewhere-1"}"#),
            ),
            ("DELETE", "/admin/secrets/hf.token", None),
        ],
    );
    finish(home, gateway);
}
