//! Anthropic connected as the page connects it (milestone 16.13; S-20.20,
//! S-16.27, S-16.25, S-16.32; the owner's decision 477, question 1):
//! `POST /admin/endpoints/anthropic` with only the typed key and the
//! ticked models, no `base_url`, so the Gateway uses the connection's
//! own address in Anthropic's own format; once applied, the model is
//! listed and a streamed chat reaches `<base_url>/messages`.
//!
//! The fake provider serves the cloud model sheet and stands in for
//! Anthropic. It is on this computer, so its address is written by hand
//! into gateway.toml (S-16.24), with no key and no models, as the page's
//! end-to-end browser test does.

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::events::EventStream;
use gateway_conformance::http::{RawResponse, post, request};
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::provider::{self, AnthropicConfig, ProviderConfig};
use gateway_fakes::record;
use gateway_fakes::rule::Rule;
use serde_json::{Value, json};

use super::setup::data;

/// The key typed on the page.
const TYPED_KEY: &str = "sk-ant-typed-on-the-page-7Hq2";

/// The sheet with Anthropic (no OpenAI-style address) and one Claude model.
fn sheet() -> String {
    let at = "2026-11-26T00:00:00Z";
    json!({
        "schema_version": 1, "generated_at": at,
        "providers": {"anthropic": {
            "display_name": "Anthropic", "tier": "prime", "status": "ok", "fetched_at": at,
            "openai_base_url": null,
            "env_vars": [{"name": "ANTHROPIC_API_KEY", "role": "key", "default": null}],
            "models": [{
                "id": "claude-test-1", "display_name": "Claude Test 1", "family": "claude",
                "variant_of": null, "variant": null, "kind": "chat",
                "context_window": 200_000, "max_output": 8_192, "languages": [],
                "images": false, "pdf_input": false, "video_input": false,
                "audio_input": false, "batch": false, "citations": false,
                "code_execution": false, "structured_outputs": false, "tool_calling": false,
                "thinking": {"supported": false, "enabled": false, "adaptive": false},
                "effort_levels": [], "default_effort": null, "pricing": null,
                "deprecation": null, "released_at": "2026-11-01"
            }]
        }}
    })
    .to_string()
}

/// `method path` with the Gateway's key and, when given, a JSON `body`.
fn call(found: &Discovery, method: &str, path: &str, body: Option<&Value>) -> RawResponse {
    match body {
        Some(body) => post(found.port, path, &[&found.bearer()], &body.to_string()).unwrap(),
        None => request(found.port, method, path, &[&found.bearer()]).unwrap(),
    }
}

/// `GET path` as JSON, answered 200.
fn get(found: &Discovery, path: &str) -> Value {
    let answer = call(found, "GET", path, None);
    assert_eq!(answer.status, 200, "{path}: {}", answer.text());
    answer.json().unwrap()
}

/// `path`'s `revision` now.
fn revision(found: &Discovery, path: &str) -> String {
    get(found, path)["revision"].as_str().unwrap().to_owned()
}

/// The fake (serving the sheet, answering as Anthropic) and a Gateway
/// with the hand-written `anthropic` connection at it, once the sheet has
/// arrived (503 while it downloads, S-20.19).
fn start() -> (TestHome, FakeServer, RunningGateway, Discovery) {
    let home = TestHome::new("s16_27_anthropic_as_the_page").unwrap();
    let root = home.root().join("provider");
    fs::create_dir_all(&root).unwrap();
    let config = ProviderConfig {
        rules: vec![
            Rule::new("/sheet.json", 200, &sheet()).header("content-type", "application/json"),
        ],
        anthropic: AnthropicConfig {
            text: vec!["Hello from ".to_owned(), "the fake Anthropic.".to_owned()],
            ..AnthropicConfig::default()
        },
        ..ProviderConfig::default()
    };
    provider::write_config(&root, &config).unwrap();
    let fake = FakeServer::start(&fake_exe("fake-provider").unwrap(), &root).unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"gateway-key\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n\n\
             [[endpoint]]\nid = \"anthropic\"\nprotocol = \"anthropic\"\nbase_url = \"{}/v1\"\n\n\
             [[profile]]\nname = \"default\"\nmodels = []\n",
            fake.url()
        ),
    )
    .unwrap();
    gateway_conformance::select_profile(&settings, "default").unwrap();
    let command = GatewayCommand::new(&home).env(
        "RUNVIL_MODELS_SHEET_URL",
        format!("{}/sheet.json", fake.url()),
    );
    let (gateway, found) = start_live(&home, command).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while call(&found, "GET", "/admin/cloud-models", None).status != 200 {
        assert!(Instant::now() < deadline, "the sheet never arrived");
        std::thread::sleep(Duration::from_millis(100));
    }
    (home, fake, gateway, found)
}

/// A streamed chat to `model`: its `content` pieces joined, and whether
/// `[DONE]` came.
fn streamed(found: &Discovery, model: &str) -> (String, bool) {
    let body = json!({"model": model, "stream": true,
                      "messages": [{"role": "user", "content": "Hello?"}]});
    let mut events = EventStream::post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &body.to_string(),
    )
    .unwrap();
    assert_eq!(events.head().status, 200);
    let mut text = String::new();
    let mut done = false;
    while let Some(block) = events.next_block(Duration::from_secs(10)).unwrap() {
        if block == "data: [DONE]" {
            done = true;
        } else if !block.starts_with(':') {
            text.push_str(
                data(&block)["choices"][0]["delta"]["content"]
                    .as_str()
                    .unwrap_or_default(),
            );
        }
    }
    (text, done)
}

#[test]
fn s16_27_s16_25_s20_20_anthropic_connected_as_the_page_sends_it_answers_in_its_own_format() {
    let (home, fake, gateway, found) = start();

    // The page's body: the key and the ticked model, no base_url (decision 477, question 1).
    let path = format!(
        "/admin/endpoints/anthropic?revision={}",
        revision(&found, "/admin/endpoints")
    );
    let sent = json!({"api_key": TYPED_KEY, "models": ["claude-test-1"]});
    let answer = call(&found, "POST", &path, Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!answer.text().contains(TYPED_KEY));
    let endpoint = &answer.json().unwrap()["endpoint"];
    assert_eq!(endpoint["protocol"], "anthropic");
    assert_eq!(endpoint["base_url"], format!("{}/v1", fake.url()));
    assert_eq!(endpoint["status"], "set");
    assert_eq!(
        endpoint["models"],
        json!([{"name": "anthropic/claude-test-1", "upstream": "claude-test-1"}])
    );

    // Applied: listed, and a streamed chat answers in OpenAI's shape.
    let path = format!(
        "/admin/config-apply?revision={}",
        revision(&found, "/admin/config-pending")
    );
    let answer = call(&found, "POST", &path, Some(&json!({})));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let models = get(&found, "/v1/models");
    let ids: Vec<&str> = models["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|one| one["id"].as_str())
        .collect();
    assert!(ids.contains(&"anthropic/claude-test-1"), "{ids:?}");
    assert_eq!(
        streamed(&found, "anthropic/claude-test-1"),
        ("Hello from the fake Anthropic.".to_owned(), true)
    );

    // Anthropic got its own format with the typed key, exactly as typed.
    let sent = record::requests(&home.root().join("provider")).unwrap();
    let chats: Vec<_> = sent
        .iter()
        .filter(|one| one.path() == "/v1/messages")
        .collect();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].header("x-api-key"), Some(TYPED_KEY));
    assert_eq!(chats[0].header("anthropic-version"), Some("2023-06-01"));
    assert!(chats[0].header("authorization").is_none());
    let json = chats[0].json().unwrap();
    assert_eq!(
        (json["model"].clone(), json["stream"].clone()),
        (json!("claude-test-1"), json!(true))
    );

    gateway.kill().unwrap();
    fake.stop().unwrap();
    home.remove().unwrap();
}
