//! Milestone 16.11 (feature 29a, part 29a-2 c): the online model entry
//! routes, `/admin/models` (E-1.9), with the rules every resource route
//! shares (E-1.6): reads with the revision and how each entry differs
//! from what runs, writes staged on top of the staged edit through the
//! same checks as `PUT /admin/config` (S-16.2's among them), 409 and 404,
//! a removal taking the aliases pointing at the entry with it, and every
//! route refusing another website (S-3.18). An entry added here answers
//! chats after the apply (the fake Anthropic provider stands in).

use std::fmt::Write as _;
use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::fake_exe;
use gateway_conformance::http::{RawResponse, exchange, post};
use gateway_fakes::FakeServer;
use gateway_fakes::provider::{self, ProviderConfig};
use gateway_fakes::record;
use serde_json::{Value, json};

use super::aliases::{at_revision, pointers};
use super::revisions::revised;
use super::staging::{dirty, file, finish, get, next, refusal, send, start};

/// The hand-written connection's key.
const KEY: &str = "sk-ant-online-models-0042";

/// The settings file: connection `claude` at `address` (Anthropic's
/// format), two online models, a local model and aliases.
fn written(address: &str) -> String {
    file(&format!(
        "\n[[endpoint]]\nid = \"claude\"\nprotocol = \"anthropic\"\nbase_url = \"{address}\"\n\
         api_key = \"{KEY}\"\n\n\
         [[model]]\nname = \"claude/sonnet\"\nupstream = \"sonnet-up\"\ncontext = 200000\n\
         endpoints = [\"claude\"]\n\n\
         [[model]]\nname = \"claude/haiku\"\ncontext = 200000\nendpoints = [\"claude\"]\n\n\
         [[local_model]]\nname = \"chat\"\nsource = \"acme/Chat-GGUF:Q4_K_M\"\n\n\
         [[alias]]\nname = \"talk\"\nmodel = \"claude/sonnet\"\n\n\
         [[alias]]\nname = \"local\"\nmodel = \"chat\"\n"
    ))
}

/// `method /admin/models` at the revision now, `query` after it.
fn write(found: &Discovery, method: &str, query: &str, body: Option<&Value>) -> RawResponse {
    at_revision(found, method, "/admin/models", query, body)
}

/// The names and `pending` of `GET /admin/models`' entries.
fn listed(found: &Discovery) -> Vec<(String, Value)> {
    get(found, "/admin/models")["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let name = entry["name"].as_str().unwrap().to_owned();
            (name, entry["pending"].clone())
        })
        .collect()
}

#[test]
fn e1_9_e1_1_the_entries_and_one_entry_are_read_with_the_revision() {
    let (home, gateway, found) = start(
        "e1_9_e1_1_the_entries_and_one_entry",
        &written("https://api.anthropic.com/v1"),
    );
    let answer = send(&found, "GET", "/admin/models", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!answer.text().contains(KEY));
    let body = answer.json().unwrap();
    let revision = body["revision"].as_str().unwrap();
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    assert_eq!(
        body["models"][0],
        json!({"name": "claude/sonnet", "upstream": "sonnet-up", "context": 200_000,
               "endpoints": ["claude"], "pending": null})
    );
    assert_eq!(
        listed(&found),
        [
            ("claude/sonnet".to_owned(), Value::Null),
            ("claude/haiku".to_owned(), Value::Null)
        ]
    );
    let one = get(&found, "/admin/models?name=claude%2Fhaiku");
    assert_eq!(one["revision"], revision);
    assert_eq!(one["model"]["pending"], Value::Null);
    assert_eq!(
        one["running"],
        json!({"name": "claude/haiku", "context": 200_000, "endpoints": ["claude"]})
    );
    // No such entry, and a local model's name: 404, not the serving
    // routes' model_not_found.
    for name in ["nope", "chat"] {
        let answer = send(&found, "GET", &format!("/admin/models?name={name}"), None);
        let (status, code, message) = refusal(&answer);
        assert_eq!((status, code.as_str()), (404, "model_entry_not_found"));
        assert!(message.contains(name), "{message}");
        assert_eq!(pointers(&answer), [""]);
    }
    finish(home, gateway);
}

#[test]
fn e1_9_e1_6_a_post_stages_a_new_entry_and_refuses_a_name_in_use() {
    let (home, gateway, found) = start(
        "e1_9_e1_6_a_post_stages_a_new_entry",
        &written("https://api.anthropic.com/v1"),
    );
    let entry = json!({"name": "claude/opus", "upstream": "opus-up", "context": 200_000,
                       "endpoints": ["claude"], "thinking": "switchable"});
    // The revision is needed; a dry run needs none and stages nothing.
    let sent = entry.to_string();
    let answer = send(&found, "POST", "/admin/models", Some(&sent));
    assert_eq!(refusal(&answer).1, "config_revision_required");
    let answer = send(&found, "POST", "/admin/models?dry_run=true", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["changes"][0]["path"],
        "model.claude/opus"
    );
    assert!(!dirty(&found));
    // `?name=` is not taken by a POST.
    let answer = write(&found, "POST", "name=claude/opus", Some(&entry));
    assert_eq!(refusal(&answer).1, "malformed_request");
    let answer = write(&found, "POST", "", Some(&entry));
    assert_eq!(answer.status, 201, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["staged"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["revision"],
        get(&found, "/admin/config-dirty")["revision"]
    );
    let mut expected = entry.clone();
    expected["pending"] = json!("added");
    assert_eq!(body["model"], expected);
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.starts_with("# The owner's comment."), "{staged}");
    assert!(staged.contains("name = \"claude/opus\""), "{staged}");
    assert!(
        staged.contains(KEY),
        "the hand-written key is kept: {staged}"
    );
    assert!(!answer.text().contains(KEY));
    assert_eq!(
        listed(&found),
        [
            ("claude/sonnet".to_owned(), Value::Null),
            ("claude/haiku".to_owned(), Value::Null),
            ("claude/opus".to_owned(), json!("added"))
        ]
    );
    // A name any model entry has, staged or written, is 409.
    for name in ["claude/opus", "claude/sonnet", "chat"] {
        let sent = json!({"name": name, "context": 1, "endpoints": ["claude"]});
        let answer = write(&found, "POST", "", Some(&sent));
        let (status, code, _) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (409, "model_entry_exists"),
            "{name}"
        );
        assert_eq!(
            answer.json().unwrap()["error"]["type"],
            "invalid_request_error"
        );
    }
    assert_eq!(fs::read_to_string(next(&home)).unwrap(), staged);
    // S-16.2's checks, each pointing into the body sent.
    let bad = [
        (
            json!({"name": "x", "context": 0, "endpoints": ["claude"]}),
            "/context",
        ),
        (
            json!({"name": "x", "context": 1, "endpoints": ["nowhere"]}),
            "/endpoints/0",
        ),
        (
            json!({"name": "x", "context": 1, "endpoints": ["claude"], "kind": "art"}),
            "/kind",
        ),
    ];
    for (sent, pointer) in bad {
        let answer = write(&found, "POST", "", Some(&sent));
        assert_eq!(refusal(&answer).1, "config_write_rejected", "{sent}");
        assert_eq!(pointers(&answer), [pointer], "{sent}");
    }
    assert_eq!(fs::read_to_string(next(&home)).unwrap(), staged);
    finish(home, gateway);
}

#[test]
fn e1_9_e1_6_put_and_patch_change_one_entry_never_renaming_it() {
    let (home, gateway, found) = start(
        "e1_9_e1_6_put_and_patch_change_one_entry",
        &written("https://api.anthropic.com/v1"),
    );
    let sent = json!({"context": 100_000, "endpoints": ["claude"]});
    let answer = write(&found, "PUT", "name=claude/haiku", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["model"],
        json!({"name": "claude/haiku", "context": 100_000, "endpoints": ["claude"],
               "pending": "changed"})
    );
    // A PATCH on top of the staged edit.
    let answer = write(
        &found,
        "PATCH",
        "name=claude%2Fsonnet",
        Some(&json!({"description": "Balanced", "upstream": null})),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let model = &answer.json().unwrap()["model"];
    assert_eq!(model["description"], "Balanced");
    assert!(model.get("upstream").is_none(), "{model}");
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains("context = 100000"), "{staged}");
    let one = get(&found, "/admin/models?name=claude/sonnet");
    assert_eq!(one["model"]["pending"], "changed");
    assert_eq!(one["running"]["upstream"], "sonnet-up");
    // Renaming, no ?name=, no such entry, and a bad value.
    let answer = write(
        &found,
        "PUT",
        "name=claude/haiku",
        Some(&json!({"name": "other", "context": 1, "endpoints": ["claude"]})),
    );
    assert_eq!(refusal(&answer).1, "malformed_request");
    assert_eq!(pointers(&answer), ["/name"]);
    let answer = write(&found, "PATCH", "", Some(&json!({"context": 1})));
    assert_eq!(refusal(&answer).1, "malformed_request");
    for method in ["PUT", "PATCH", "DELETE"] {
        let body = (method != "DELETE").then(|| json!({"context": 1}));
        let answer = write(&found, method, "name=chat", body.as_ref());
        assert_eq!(refusal(&answer).1, "model_entry_not_found", "{method}");
    }
    let answer = write(
        &found,
        "PATCH",
        "name=claude/haiku",
        Some(&json!({"thinking": "sometimes"})),
    );
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert_eq!(pointers(&answer), ["/thinking"]);
    finish(home, gateway);
}

#[test]
fn e1_9_s16_28_a_delete_removes_the_aliases_pointing_at_the_entry() {
    let (home, gateway, found) = start(
        "e1_9_s16_28_a_delete_removes_the_aliases",
        &written("https://api.anthropic.com/v1"),
    );
    let answer = write(&found, "DELETE", "name=claude/sonnet&dry_run=true", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["dry_run"], true);
    assert!(!dirty(&found));
    let answer = write(&found, "DELETE", "name=claude/sonnet", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(
        body["removed"],
        json!({"model": "claude/sonnet", "aliases": ["talk"]})
    );
    assert_eq!(body["staged"].as_array().unwrap().len(), 1);
    assert!(body["revision"].is_string());
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(!staged.contains("claude/sonnet"), "{staged}");
    assert!(!staged.contains("talk"), "{staged}");
    assert!(
        staged.contains("[[endpoint]]"),
        "the connection stays: {staged}"
    );
    assert!(staged.contains("name = \"local\""), "{staged}");
    // Still listed, last, as removed; still read by name; writes are 404.
    assert_eq!(
        listed(&found),
        [
            ("claude/haiku".to_owned(), Value::Null),
            ("claude/sonnet".to_owned(), json!("removed"))
        ]
    );
    let one = get(&found, "/admin/models?name=claude/sonnet");
    assert_eq!(one["model"]["pending"], "removed");
    assert_eq!(one["running"]["name"], "claude/sonnet");
    let answer = write(&found, "DELETE", "name=claude/sonnet", None);
    assert_eq!(refusal(&answer).1, "model_entry_not_found");
    assert_eq!(
        fs::read_to_string(settings_path(&home)).unwrap(),
        written("https://api.anthropic.com/v1")
    );
    finish(home, gateway);
}

/// `method path` with the key, `Origin: http://evil.example` and `body`.
fn from_elsewhere(found: &Discovery, method: &str, path: &str, body: Option<&str>) -> RawResponse {
    let port = found.port;
    let mut text = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\n\
         Origin: http://evil.example\r\nContent-Type: application/json\r\n",
        found.bearer()
    );
    let body = body.unwrap_or_default();
    write!(text, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    exchange(port, &text).unwrap()
}

/// Every route of `routes` (`path` at the revision now) refuses another
/// website with 403 `origin_not_allowed` and stages nothing (S-3.18).
pub(super) fn refused_from_elsewhere(found: &Discovery, routes: &[(&str, &str, Option<&str>)]) {
    for (method, path, body) in routes {
        let path = if *method == "GET" {
            (*path).to_owned()
        } else {
            let (bare, query) = path.split_once('?').unwrap_or((path, ""));
            let revised = revised(found, bare);
            if query.is_empty() {
                revised
            } else {
                format!("{revised}&{query}")
            }
        };
        let answer = from_elsewhere(found, method, &path, *body);
        let (status, code, _) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (403, "origin_not_allowed"),
            "{method} {path}"
        );
    }
    assert!(!dirty(found));
}

#[test]
fn s3_18_e1_9_every_online_model_route_refuses_another_website() {
    let (home, gateway, found) = start(
        "s3_18_e1_9_every_online_model_route_refuses",
        &written("https://api.anthropic.com/v1"),
    );
    refused_from_elsewhere(
        &found,
        &[
            ("GET", "/admin/models", None),
            ("GET", "/admin/models?name=claude/haiku", None),
            (
                "POST",
                "/admin/models",
                Some(r#"{"name": "m", "context": 1, "endpoints": ["claude"]}"#),
            ),
            (
                "PUT",
                "/admin/models?name=claude/haiku",
                Some(r#"{"context": 1, "endpoints": ["claude"]}"#),
            ),
            (
                "PATCH",
                "/admin/models?name=claude/haiku",
                Some(r#"{"context": 1}"#),
            ),
            ("DELETE", "/admin/models?name=claude/haiku", None),
        ],
    );
    finish(home, gateway);
}

#[test]
fn e1_9_s2_9_an_entry_added_here_answers_chats_after_the_apply() {
    let probe = gateway_conformance::TestHome::new("e1_9_s2_9_entry_at_apply_provider").unwrap();
    let root = probe.root().join("provider");
    fs::create_dir_all(&root).unwrap();
    provider::write_config(&root, &ProviderConfig::default()).unwrap();
    let fake = FakeServer::start(&fake_exe("fake-provider").unwrap(), &root).unwrap();
    let address = format!("{}/v1", fake.url());
    let (home, gateway, found) = start("e1_9_s2_9_entry_at_apply", &written(&address));
    let entry = json!({"name": "claude/opus", "upstream": "opus-up", "context": 200_000,
                       "endpoints": ["claude"]});
    let answer = write(&found, "POST", "", Some(&entry));
    assert_eq!(answer.status, 201, "{}", answer.text());
    let answer = send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["restart_required"], false);
    let listed = get(&found, "/v1/models");
    let names: Vec<&str> = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    assert!(names.contains(&"claude/opus"), "{names:?}");
    let chat = json!({"model": "claude/opus", "messages": [{"role": "user", "content": "hi"}]});
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &chat.to_string(),
    )
    .unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["choices"][0]["message"]["content"],
        "Hello."
    );
    let sent = record::requests(&root).unwrap();
    let last = sent.last().unwrap();
    assert_eq!(last.path(), "/v1/messages");
    assert_eq!(last.header("x-api-key"), Some(KEY));
    assert_eq!(last.json().unwrap()["model"], "opus-up");
    finish(home, gateway);
    fake.stop().unwrap();
    probe.remove().unwrap();
}
