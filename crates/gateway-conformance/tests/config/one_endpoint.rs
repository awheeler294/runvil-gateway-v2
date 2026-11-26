//! Milestone 16.11 (feature 29a, part 29a-2 c): one connection read and
//! changed, `GET` and `PATCH /admin/endpoints/{id}` (E-1.10): the
//! connection as it will be once applied, its headers and key never
//! shown (S-2.12), with `pending` and `running` (E-1.6); a merge patch of
//! its keys staged with the revision and the dry run, a new address
//! clearing its key (D-78) and checked as S-16.24 says, and both routes
//! refusing another website (S-3.18). A change applied reaches the fake
//! Anthropic provider with the key kept.

use std::fs;

use gateway_conformance::discovery::{Discovery, log_path};
use gateway_conformance::fake_exe;
use gateway_conformance::http::{RawResponse, post};
use gateway_fakes::FakeServer;
use gateway_fakes::provider::{self, ProviderConfig};
use gateway_fakes::record;
use serde_json::{Value, json};

use super::aliases::{at_revision, pointers};
use super::online_models::refused_from_elsewhere;
use super::revisions::revised;
use super::staging::{dirty, file, finish, get, next, next_keys, refusal, send, start};

/// The connection's key, written in the file.
const KEY: &str = "sk-ant-one-endpoint-5150";

/// A header value, written in the file: a key too (decision 397).
const TEAM: &str = "team-secret-value-77";

/// A key sent to the route.
const NEW_KEY: &str = "sk-ant-patched-key-9876";

/// The settings file: connection `claude` (Anthropic's format) at
/// `address`, with its key and a header, and one model.
fn written(address: &str) -> String {
    file(&format!(
        "\n[[endpoint]]\nid = \"claude\"\nprotocol = \"anthropic\"\nbase_url = \"{address}\"\n\
         api_key = \"{KEY}\"\nheaders = {{ \"X-Team\" = \"{TEAM}\" }}\n\n\
         [[model]]\nname = \"claude/sonnet\"\nupstream = \"sonnet-up\"\ncontext = 200000\n\
         endpoints = [\"claude\"]\n"
    ))
}

/// `PATCH /admin/endpoints/{id}` with `body`, at the revision now.
fn patch(found: &Discovery, id: &str, query: &str, body: &Value) -> RawResponse {
    let path = format!("/admin/endpoints/{id}");
    at_revision(found, "PATCH", &path, query, Some(body))
}

/// The connection `claude` as both routes show it, `pending` aside.
fn claude(status: &str, hint: &Value) -> Value {
    json!({"id": "claude", "protocol": "anthropic", "base_url": "https://api.anthropic.com/v1",
           "status": status, "hint": hint,
           "models": [{"name": "claude/sonnet", "upstream": "sonnet-up"}],
           "headers": {"X-Team": "***"}})
}

#[test]
fn e1_10_e1_1_s2_12_one_connection_is_read_with_its_headers_and_key_hidden() {
    let (home, gateway, found) = start(
        "e1_10_e1_1_one_connection_is_read",
        &written("https://api.anthropic.com/v1"),
    );
    let answer = send(&found, "GET", "/admin/endpoints/claude", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!answer.text().contains(KEY) && !answer.text().contains(TEAM));
    let body = answer.json().unwrap();
    let revision = body["revision"].as_str().unwrap();
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    let mut expected = claude("set", &json!("sk-\u{2026}5150"));
    assert_eq!(body["running"], expected);
    expected["pending"] = Value::Null;
    assert_eq!(body["endpoint"], expected);
    // No such connection: 404, with the list of problems.
    let answer = send(&found, "GET", "/admin/endpoints/nope", None);
    let (status, code, message) = refusal(&answer);
    assert_eq!((status, code.as_str()), (404, "endpoint_not_found"));
    assert!(message.contains("nope"), "{message}");
    assert_eq!(pointers(&answer), [""]);
    // A connection staged: added, not running; one staged as removed is
    // still read.
    let sent = json!({"api_key": NEW_KEY, "models": [{"upstream": "gpt-x", "context": 1000}]});
    let answer = at_revision(&found, "POST", "/admin/endpoints/openai", "", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let one = get(&found, "/admin/endpoints/openai");
    assert_eq!(one["endpoint"]["pending"], "added");
    assert_eq!(one["endpoint"]["status"], "set");
    assert_eq!(one["endpoint"]["headers"], json!({}));
    assert_eq!(one["running"], Value::Null);
    let answer = at_revision(&found, "DELETE", "/admin/endpoints/claude", "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let one = get(&found, "/admin/endpoints/claude");
    assert_eq!(one["endpoint"]["pending"], "removed");
    assert_eq!(one["running"]["id"], "claude");
    assert!(!one.to_string().contains(NEW_KEY));
    finish(home, gateway);
}

#[test]
fn e1_10_e1_6_d78_a_patch_stages_some_keys_and_a_new_address_clears_the_key() {
    let (home, gateway, found) = start(
        "e1_10_e1_6_d78_a_patch_stages_some_keys",
        &written("https://api.anthropic.com/v1"),
    );
    let sent = json!({"headers": {"X-Extra": "added"}});
    let path = "/admin/endpoints/claude";
    let answer = send(&found, "PATCH", path, Some(&sent.to_string()));
    assert_eq!(refusal(&answer).1, "config_revision_required");
    let answer = patch(&found, "claude", "dry_run=true", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["dry_run"], true);
    assert!(!dirty(&found));
    // Headers merge; the key and the hidden header are kept.
    let answer = patch(&found, "claude", "", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["staged"].as_array().unwrap().len(), 1);
    assert!(body["revision"].is_string());
    let mut expected = claude("set", &json!("sk-\u{2026}5150"));
    expected["headers"] = json!({"X-Team": "***", "X-Extra": "***"});
    expected["pending"] = json!("changed");
    assert_eq!(body["endpoint"], expected);
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains(TEAM) && staged.contains(KEY), "{staged}");
    assert!(staged.contains("added"), "{staged}");
    // A new protocol keeps the key; a header set to null goes.
    let sent = json!({"protocol": "openai", "headers": {"X-Extra": null}});
    let answer = patch(&found, "claude", "", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let endpoint = &answer.json().unwrap()["endpoint"];
    assert_eq!(endpoint["protocol"], "openai");
    assert_eq!(endpoint["status"], "set");
    assert_eq!(endpoint["headers"], json!({"X-Team": "***"}));
    // A new address clears the key and the hidden header (D-78).
    let sent = json!({"base_url": "https://proxy.example/v1"});
    let answer = patch(&found, "claude", "", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let endpoint = &answer.json().unwrap()["endpoint"];
    assert_eq!(endpoint["base_url"], "https://proxy.example/v1");
    assert_eq!(
        (&endpoint["status"], &endpoint["hint"]),
        (&json!("missing"), &Value::Null)
    );
    assert_eq!(endpoint["headers"], json!({}));
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(!staged.contains(KEY) && !staged.contains(TEAM), "{staged}");
    // With new key text in the same write, the key is the new one.
    let sent = json!({"base_url": "https://other.example/v1", "api_key": NEW_KEY});
    let answer = patch(&found, "claude", "", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!answer.text().contains(NEW_KEY));
    let endpoint = &answer.json().unwrap()["endpoint"];
    assert_eq!(endpoint["status"], "set");
    assert_eq!(endpoint["hint"], "sk-\u{2026}9876");
    let keys = fs::read(next_keys(&home)).unwrap();
    assert!(
        !String::from_utf8_lossy(&keys).contains(NEW_KEY),
        "saved encrypted"
    );
    assert!(!fs::read_to_string(next(&home)).unwrap().contains(NEW_KEY));
    finish(home, gateway);
}

#[test]
fn e1_10_s16_24_e1_5_refusals_stage_nothing_and_point_into_the_patch() {
    let (home, gateway, found) = start(
        "e1_10_s16_24_e1_5_refusals_stage_nothing",
        &written("https://api.anthropic.com/v1"),
    );
    let cases = [
        (json!({"id": "renamed"}), 400, "malformed_request", "/id"),
        (
            json!({"base_url": "http://192.168.1.10:1234/v1"}),
            400,
            "malformed_request",
            "/base_url",
        ),
        (
            json!({"base_url": "http://metadata.google.internal/v1"}),
            400,
            "malformed_request",
            "/base_url",
        ),
        (
            json!({"protocol": "smoke"}),
            422,
            "config_write_rejected",
            "/protocol",
        ),
        (
            json!({"models": ["x"]}),
            422,
            "config_write_rejected",
            "/models",
        ),
        (
            json!({"api_key": "${HOME}"}),
            422,
            "config_write_rejected",
            "/api_key",
        ),
    ];
    for (sent, status, code, pointer) in cases {
        let answer = patch(&found, "claude", "", &sent);
        let (got, found_code, _) = refusal(&answer);
        assert_eq!((got, found_code.as_str()), (status, code), "{sent}");
        assert_eq!(pointers(&answer), [pointer], "{sent}");
    }
    let answer = patch(&found, "nope", "", &json!({"protocol": "openai"}));
    assert_eq!(refusal(&answer).1, "endpoint_not_found");
    let answer = send(
        &found,
        "PATCH",
        &revised(&found, "/admin/endpoints/claude"),
        Some("[1]"),
    );
    assert_eq!(refusal(&answer).1, "malformed_request");
    assert!(!dirty(&found));
    finish(home, gateway);
}

#[test]
fn s3_18_e1_10_reading_and_changing_one_connection_refuse_another_website() {
    let (home, gateway, found) = start(
        "s3_18_e1_10_one_connection_refuses",
        &written("https://api.anthropic.com/v1"),
    );
    refused_from_elsewhere(
        &found,
        &[
            ("GET", "/admin/endpoints/claude", None),
            (
                "PATCH",
                "/admin/endpoints/claude",
                Some(r#"{"protocol": "openai"}"#),
            ),
        ],
    );
    finish(home, gateway);
}

#[test]
fn e1_10_s2_9_s3_15_a_change_applied_reaches_anthropic_with_the_key_kept() {
    let probe = gateway_conformance::TestHome::new("e1_10_s2_9_change_applied_provider").unwrap();
    let root = probe.root().join("provider");
    fs::create_dir_all(&root).unwrap();
    provider::write_config(&root, &ProviderConfig::default()).unwrap();
    let fake = FakeServer::start(&fake_exe("fake-provider").unwrap(), &root).unwrap();
    let address = format!("{}/v1", fake.url());
    let (home, gateway, found) = start("e1_10_s2_9_change_applied", &written(&address));
    // The hand-written address on this computer, left as it is (a
    // trailing `/` is the same address, S-16.1), passes.
    let sent = json!({"base_url": format!("{address}/"), "headers": {"X-Extra": "added"}});
    let answer = patch(&found, "claude", "", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["restart_required"], false);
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
    let last = sent.last().unwrap();
    assert_eq!(last.path(), "/v1/messages");
    assert_eq!(last.header("x-api-key"), Some(KEY));
    assert_eq!(last.header("x-team"), Some(TEAM));
    assert_eq!(last.header("x-extra"), Some("added"));
    let one = get(&found, "/admin/endpoints/claude");
    assert_eq!(one["endpoint"]["pending"], Value::Null);
    assert_eq!(
        one["running"]["headers"],
        json!({"X-Team": "***", "X-Extra": "***"})
    );
    let log = fs::read_to_string(log_path(&home)).unwrap_or_default();
    assert!(!log.contains(KEY) && !log.contains(TEAM), "{log}");
    finish(home, gateway);
    fake.stop().unwrap();
    probe.remove().unwrap();
}

/// `POST /admin/config-revert`: nothing staged afterwards.
fn revert(found: &Discovery) {
    let answer = send(found, "POST", "/admin/config-revert", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!dirty(found));
}

#[test]
fn e1_10_d78_s16_1_only_a_trailing_slash_keeps_the_key_any_other_change_clears_it() {
    let (home, gateway, found) = start(
        "e1_10_d78_only_a_trailing_slash_keeps_the_key",
        &written("https://api.anthropic.com/v1"),
    );
    // A trailing `/` added is the same address: key and header kept, as
    // connecting compares them (S-16.27).
    let answer = patch(
        &found,
        "claude",
        "",
        &json!({"base_url": "https://api.anthropic.com/v1/"}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let endpoint = &answer.json().unwrap()["endpoint"];
    assert_eq!(endpoint["status"], "set");
    assert_eq!(endpoint["headers"], json!({"X-Team": "***"}));
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains(KEY) && staged.contains(TEAM), "{staged}");
    revert(&found);
    // Only the scheme, only the port, only the path: each clears both;
    // "***" sent with the move keeps nothing either.
    for moved in [
        "http://api.anthropic.com/v1",
        "https://api.anthropic.com:8443/v1",
        "https://api.anthropic.com/v2",
    ] {
        for sent in [
            json!({"base_url": moved}),
            json!({"base_url": moved, "api_key": "***", "headers": {"X-Team": "***"}}),
        ] {
            let answer = patch(&found, "claude", "", &sent);
            assert_eq!(answer.status, 200, "{sent}: {}", answer.text());
            let endpoint = &answer.json().unwrap()["endpoint"];
            assert_eq!(endpoint["base_url"], moved);
            assert_eq!(
                (&endpoint["status"], &endpoint["hint"]),
                (&json!("missing"), &Value::Null),
                "{sent}"
            );
            assert_eq!(endpoint["headers"], json!({}), "{sent}");
            let staged = fs::read_to_string(next(&home)).unwrap();
            assert!(
                !staged.contains(KEY) && !staged.contains(TEAM),
                "{sent}: {staged}"
            );
            assert!(!staged.contains("***"), "{staged}");
            revert(&found);
        }
    }
    finish(home, gateway);
}

#[test]
fn e1_10_e1_4_s2_8_s2_12_the_dry_run_and_the_review_show_no_key_or_header_value() {
    let (home, gateway, found) = start(
        "e1_10_e1_4_dry_run_and_review_show_no_key",
        &written("https://api.anthropic.com/v1"),
    );
    let literal = "header-literal-4321";
    let sent = json!({"base_url": "https://proxy.example/v1", "api_key": NEW_KEY,
                      "headers": {"X-Proxy": literal}});
    let answer = patch(&found, "claude", "dry_run=true", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let text = answer.text();
    assert_eq!(answer.json().unwrap()["dry_run"], true);
    for secret in [KEY, TEAM, NEW_KEY, literal] {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
    assert!(!dirty(&found));
    let answer = patch(&found, "claude", "", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let review = send(&found, "GET", "/admin/config-pending", None);
    assert_eq!(review.status, 200, "{}", review.text());
    let text = review.text();
    for secret in [KEY, TEAM, NEW_KEY, literal] {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
    let body = review.json().unwrap();
    let paths: Vec<&str> = body["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| row["path"].as_str())
        .collect();
    assert!(paths.contains(&"endpoint.claude.base_url"), "{paths:?}");
    assert!(paths.contains(&"endpoint.claude.api_key"), "{paths:?}");
    finish(home, gateway);
}
