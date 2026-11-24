//! Milestone 15.4 (feature 29a, part 29a-1 c): the endpoint routes, from
//! outside. `GET /admin/endpoints` lists the connections in effect with
//! their keys only as `status` and `hint` (S-16.25, S-16.26, S-2.12);
//! `POST` and `DELETE /admin/endpoints/{id}` stage a connection, its key
//! and models, or its removal, with the revision, the dry run and refusals
//! pointing into the body (S-16.27, S-16.28, S-16.24, E-1.1, E-1.2, E-1.4,
//! E-1.5); after the apply they take effect with no restart (S-2.9,
//! S-2.13, S-2.14).

use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::fake_exe;
use gateway_conformance::http::{RawResponse, post};
use gateway_fakes::FakeServer;
use gateway_fakes::provider::{self, ProviderConfig};
use gateway_fakes::record;
use serde_json::{Value, json};

use super::aliases::{at_revision, pointers};
use super::revisions::{bare, revised};
use super::staging::{file, finish, get, next, next_keys, refusal, send, start};

/// The hand-written connection's key.
const FILE_KEY: &str = "sk-file-key-12345";

/// A key sent to the routes.
const ROUTE_KEY: &str = "sk-route-key-abcdef";

/// The settings file: connection `local` (on this computer, written by
/// hand) at `address`, with `key_line`, one model and an alias to it.
fn written(address: &str, key_line: &str) -> String {
    file(&format!(
        "\n[[endpoint]]\nid = \"local\"\nbase_url = \"{address}\"\n{key_line}\n\n\
         [[model]]\nname = \"local/chat\"\nupstream = \"real-chat\"\ncontext = 32768\n\
         endpoints = [\"local\"]\n\n[[alias]]\nname = \"talk\"\nmodel = \"local/chat\"\n"
    ))
}

/// `POST /admin/endpoints/{id}` with `body`, at the revision now.
fn connect(found: &Discovery, id: &str, query: &str, body: &Value) -> RawResponse {
    at_revision(
        found,
        "POST",
        &format!("/admin/endpoints/{id}"),
        query,
        Some(body),
    )
}

/// `POST /admin/config-apply` at the revision now, as JSON without its
/// revision.
fn apply(found: &Discovery) -> Value {
    let answer = send(found, "POST", &revised(found, "/admin/config-apply"), None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    bare(answer.json().unwrap())
}

#[test]
fn s16_25_s16_26_e1_1_s2_12_the_list_shows_connections_in_effect_without_keys() {
    let key_line = format!("api_key = \"{FILE_KEY}\"");
    let (home, gateway, found) = start(
        "s16_26_the_endpoint_list",
        &written("http://127.0.0.1:9/v1/", &key_line),
    );
    let answer = send(&found, "GET", "/admin/endpoints", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!answer.text().contains(FILE_KEY));
    let body = answer.json().unwrap();
    let revision = body["revision"].as_str().unwrap();
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    let supported = body["supported"].as_object().unwrap();
    assert_eq!(supported.len(), 15);
    assert_eq!(supported["anthropic"], "anthropic");
    assert_eq!(supported["gemini"], "openai");
    let ids: Vec<&String> = supported.keys().collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted);
    assert_eq!(
        body["endpoints"],
        json!([{"id": "local", "protocol": "openai", "base_url": "http://127.0.0.1:9/v1",
                "status": "set", "hint": "sk-\u{2026}2345",
                "models": [{"name": "local/chat", "upstream": "real-chat"}]}])
    );
    // This computer only, with the key (S-3.4, S-3.6).
    let keyless =
        gateway_conformance::http::request(found.port, "GET", "/admin/endpoints", &[]).unwrap();
    assert_eq!(keyless.status, 401);
    finish(home, gateway);
}

#[test]
fn s16_27_s16_32_e1_2_e1_4_connecting_stages_the_connection_its_key_and_models() {
    let (home, gateway, found) = start(
        "s16_27_connecting_stages",
        &written("http://127.0.0.1:9/v1", ""),
    );
    let sent = json!({"api_key": format!("  {ROUTE_KEY} "),
                      "models": ["gpt-x", {"upstream": "gpt-y", "context": 8192}]});
    // No revision: 428; a dry run needs none and stages nothing (E-1.2, E-1.4).
    let answer = send(
        &found,
        "POST",
        "/admin/endpoints/openai",
        Some(&sent.to_string()),
    );
    assert_eq!(refusal(&answer).1, "config_revision_required");
    // A model with no context, from the item or the sheet: 422 at the item.
    let answer = connect(&found, "openai", "", &sent);
    let (status, code, message) = refusal(&answer);
    assert_eq!((status, code.as_str()), (422, "config_write_rejected"));
    assert_eq!(
        message,
        "`openai/gpt-x`: context is required (the cloud model sheet gives none for this model)"
    );
    assert_eq!(pointers(&answer), ["/models/0"]);
    let sent = json!({"api_key": format!("  {ROUTE_KEY} "),
                      "models": [{"upstream": "gpt-x", "context": 4096}, {"upstream": "gpt-y", "context": 8192}]});
    let answer = send(
        &found,
        "POST",
        "/admin/endpoints/openai?dry_run=true",
        Some(&sent.to_string()),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["dry_run"], true);
    assert!(!next(&home).exists());
    let answer = connect(&found, "openai", "", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!answer.text().contains(ROUTE_KEY));
    let body = bare(answer.json().unwrap());
    assert_eq!(
        body["endpoint"],
        json!({"id": "openai", "protocol": "openai", "base_url": "https://api.openai.com/v1",
               "status": "set", "hint": "sk-\u{2026}cdef",
               "models": [{"name": "openai/gpt-x", "upstream": "gpt-x"},
                          {"name": "openai/gpt-y", "upstream": "gpt-y"}]})
    );
    assert_eq!(body["staged"].as_array().unwrap().len(), 2);
    // Staged, the key encrypted, nothing in effect yet.
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains("openai/gpt-y") && !staged.contains(ROUTE_KEY));
    assert!(
        !fs::read_to_string(next_keys(&home))
            .unwrap()
            .contains(ROUTE_KEY)
    );
    let listed = get(&found, "/admin/endpoints");
    assert_eq!(listed["endpoints"].as_array().unwrap().len(), 1);
    // More models on top of the staged edit keep the staged key.
    let more = json!({"models": [{"upstream": "gpt-z", "context": 2048}, {"upstream": "gpt-x"}]});
    let answer = connect(&found, "openai", "", &more);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["endpoint"]["status"], "set");
    assert_eq!(body["endpoint"]["models"].as_array().unwrap().len(), 3);
    finish(home, gateway);
}

#[test]
fn s16_27_s16_24_e1_5_refusals_stage_nothing_and_point_into_the_body() {
    let (home, gateway, found) = start("s16_27_refusals", &written("http://127.0.0.1:9/v1", ""));
    let cases = [
        (
            "a%20b",
            json!({"api_key": "k"}),
            "endpoint ids are letters, digits, - and _",
            "",
        ),
        (
            "mine",
            json!({"api_key": "k"}),
            "`mine` is not a known provider: send its base_url",
            "",
        ),
        (
            "mine",
            json!({"api_key": "k", "base_url": "http://192.168.1.10:1234/v1"}),
            "endpoint \"mine\".base_url: http://192.168.1.10:1234/v1 is on this computer or the home network: such an address can only be written in gateway.toml by hand",
            "/base_url",
        ),
        (
            "openai",
            json!({}),
            "an API key is needed to connect this provider",
            "/api_key",
        ),
        // The hand-written connection has no key to keep.
        (
            "local",
            json!({"models": [{"upstream": "x", "context": 5}]}),
            "an API key is needed to connect this provider",
            "/api_key",
        ),
        (
            "openai",
            json!({"models": 5}),
            "models must be a list",
            "/models",
        ),
    ];
    for (id, sent, message, pointer) in cases {
        let answer = connect(&found, id, "", &sent);
        let (status, code, said) = refusal(&answer);
        assert_eq!(
            (status, code.as_str(), said.as_str()),
            (400, "malformed_request", message),
            "{id} {sent}"
        );
        assert_eq!(pointers(&answer), [pointer], "{id} {sent}");
    }
    // The hand-written address, left unchanged, stays allowed with a key.
    let sent = json!({"api_key": ROUTE_KEY, "models": [{"upstream": "x", "context": 5}]});
    let answer = connect(&found, "local", "dry_run=true", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!next(&home).exists());
    finish(home, gateway);
}

#[test]
fn s16_28_disconnecting_stages_the_removal_with_its_models_and_aliases() {
    let key_line = format!("api_key = \"{FILE_KEY}\"");
    let (home, gateway, found) = start(
        "s16_28_disconnecting",
        &written("http://127.0.0.1:9/v1", &key_line),
    );
    let answer = at_revision(&found, "DELETE", "/admin/endpoints/nope", "", None);
    let (status, code, message) = refusal(&answer);
    assert_eq!(
        (status, code.as_str(), message.as_str()),
        (404, "endpoint_not_found", "no endpoint `nope`")
    );
    let answer = at_revision(&found, "DELETE", "/admin/endpoints/local", "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = bare(answer.json().unwrap());
    assert_eq!(
        body["removed"],
        json!({"endpoint": "local", "models": ["local/chat"], "aliases": ["talk"]})
    );
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(!staged.contains("[[endpoint]]") && !staged.contains("talk"));
    finish(home, gateway);
}

#[test]
fn s2_9_s2_13_s16_27_s16_28_connections_take_effect_at_apply_with_no_restart() {
    let probe = gateway_conformance::TestHome::new("s2_9_endpoints_at_apply_provider").unwrap();
    let root = probe.root().join("provider");
    fs::create_dir_all(&root).unwrap();
    provider::write_config(&root, &ProviderConfig::default()).unwrap();
    let fake = FakeServer::start(&fake_exe("fake-provider").unwrap(), &root).unwrap();
    let address = format!("{}/v1", fake.url());
    let (home, gateway, found) = start("s2_9_endpoints_at_apply", &written(&address, ""));
    let sent = json!({"api_key": ROUTE_KEY, "models": [{"upstream": "real-2", "context": 32768}]});
    let answer = connect(&found, "local", "", &sent);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        apply(&found),
        json!({"applied": true, "reloaded": true, "restart_required": false})
    );
    let listed = get(&found, "/v1/models");
    let names: Vec<&str> = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    assert!(names.contains(&"local/real-2"), "{names:?}");
    let chat = json!({"model": "local/real-2", "messages": [{"role": "user", "content": "hi"}]});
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
    assert_eq!(
        last.header("authorization"),
        Some(format!("Bearer {ROUTE_KEY}").as_str())
    );
    let listed = get(&found, "/admin/endpoints");
    assert_eq!(listed["endpoints"][0]["status"], "set");
    assert_eq!(listed["endpoints"][0]["hint"], "sk-\u{2026}cdef");
    // Disconnected and applied: gone at once, its saved key with it.
    let answer = at_revision(&found, "DELETE", "/admin/endpoints/local", "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(apply(&found)["restart_required"], false);
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &chat.to_string(),
    )
    .unwrap();
    assert_eq!(answer.status, 404, "{}", answer.text());
    let secrets = settings_path(&home).with_file_name("gateway.secrets.toml");
    let kept = fs::read_to_string(&secrets).unwrap_or_default();
    assert!(!kept.contains("endpoint.local.api_key"), "{kept}");
    assert_eq!(get(&found, "/admin/endpoints")["endpoints"], json!([]));
    finish(home, gateway);
    fake.stop().unwrap();
    probe.remove().unwrap();
}
