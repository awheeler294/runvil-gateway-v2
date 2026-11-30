//! Google Gemini connected as the page connects it (milestone 21.3;
//! S-20.20, S-16.27, S-16.25; decision 627): `POST /admin/endpoints/gemini`
//! with only the typed key and the ticked models, no `base_url`, so the
//! Gateway uses the connection's own address in Google's own format; once
//! applied, the model is listed and a streamed chat reaches
//! `<base_url>/models/<model>:streamGenerateContent?alt=sse`.
//!
//! The fake provider serves the cloud model sheet and stands in for
//! Google. It is on this computer, so its address is written by hand into
//! gateway.toml (S-16.24), with no key and no models, as the page's
//! end-to-end browser test does.

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::events::EventStream;
use gateway_conformance::http::{RawResponse, post, request};
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::provider::{self, GeminiConfig, ProviderConfig};
use gateway_fakes::record;
use gateway_fakes::rule::Rule;
use serde_json::{Value, json};

use super::setup::data;

/// The key typed on the page.
const TYPED_KEY: &str = "AIza-typed-on-the-page-9Kp3";

/// The sheet with Google Gemini (its OpenAI-style address, which the
/// Gateway no longer uses for a new connection) and one chat model.
fn sheet() -> String {
    let at = "2026-11-29T00:00:00Z";
    json!({
        "schema_version": 1, "generated_at": at,
        "providers": {"gemini": {
            "display_name": "Google Gemini", "tier": "prime", "status": "ok", "fetched_at": at,
            "openai_base_url": "https://generativelanguage.googleapis.com/v1beta/openai/",
            "env_vars": [{"name": "GEMINI_API_KEY", "role": "key", "default": null}],
            "models": [{
                "id": "gemini-test-1", "display_name": "Gemini Test 1", "family": "gemini",
                "variant_of": null, "variant": null, "kind": "chat",
                "context_window": 1_000_000, "max_output": 8_192, "languages": [],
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

/// `path`'s `revision` now.
fn revision(found: &Discovery, path: &str) -> String {
    let answer = call(found, "GET", path, None);
    assert_eq!(answer.status, 200, "{path}: {}", answer.text());
    answer.json().unwrap()["revision"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The fake (serving the sheet, answering as Google) and a Gateway with
/// the hand-written `gemini` connection at it, once the sheet has arrived.
fn start() -> (TestHome, FakeServer, RunningGateway, Discovery) {
    let home = TestHome::new("s16_27_gemini_as_the_page").unwrap();
    let root = home.root().join("provider");
    fs::create_dir_all(&root).unwrap();
    let config = ProviderConfig {
        rules: vec![
            Rule::new("/sheet.json", 200, &sheet()).header("content-type", "application/json"),
        ],
        gemini: GeminiConfig {
            text: vec!["Hello from ".to_owned(), "the fake Gemini.".to_owned()],
            ..GeminiConfig::default()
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
             [[endpoint]]\nid = \"gemini\"\nprotocol = \"gemini\"\nbase_url = \"{}/v1beta\"\n\n\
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

#[test]
fn s16_27_s16_25_s20_20_gemini_connected_as_the_page_sends_it_answers_in_its_own_format() {
    let (home, fake, gateway, found) = start();
    let root = home.root().join("provider");
    let supported = call(&found, "GET", "/admin/endpoints", None)
        .json()
        .unwrap();
    assert_eq!(supported["supported"]["gemini"], "gemini");

    // The page's body: the key and the ticked model, no base_url (decision 627).
    let path = format!(
        "/admin/endpoints/gemini?revision={}",
        revision(&found, "/admin/endpoints")
    );
    let sent = json!({"api_key": TYPED_KEY, "models": ["gemini-test-1"]});
    let answer = call(&found, "POST", &path, Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!answer.text().contains(TYPED_KEY));
    let endpoint = &answer.json().unwrap()["endpoint"];
    assert_eq!(endpoint["protocol"], "gemini");
    assert_eq!(endpoint["base_url"], format!("{}/v1beta", fake.url()));
    assert_eq!(endpoint["status"], "set");

    // Applied: listed, and a streamed chat answers in OpenAI's shape.
    let path = format!(
        "/admin/config-apply?revision={}",
        revision(&found, "/admin/config-pending")
    );
    let answer = call(&found, "POST", &path, Some(&json!({})));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let models = call(&found, "GET", "/v1/models", None).text();
    assert!(models.contains("\"gemini/gemini-test-1\""), "{models}");
    let body = json!({"model": "gemini/gemini-test-1", "stream": true,
        "messages": [{"role": "user", "content": "Hello?"}]});
    let mut events = EventStream::post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &body.to_string(),
    )
    .unwrap();
    assert_eq!(events.head().status, 200);
    let mut blocks = Vec::new();
    while let Some(block) = events.next_block(Duration::from_secs(10)).unwrap() {
        blocks.push(block);
    }
    let text: String = blocks
        .iter()
        .filter(|block| block.starts_with("data: {"))
        .map(|block| {
            data(block)["choices"][0]["delta"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(text, "Hello from the fake Gemini.");
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));

    // Google got its own format with the typed key, exactly as typed.
    let sent = record::requests(&root).unwrap();
    let chats: Vec<_> = sent
        .iter()
        .filter(|one| one.path().contains("/models/"))
        .collect();
    assert_eq!(chats.len(), 1);
    assert_eq!(
        chats[0].target,
        "/v1beta/models/gemini-test-1:streamGenerateContent?alt=sse"
    );
    assert_eq!(chats[0].header("x-goog-api-key"), Some(TYPED_KEY));
    assert!(chats[0].header("authorization").is_none());

    gateway.kill().unwrap();
    fake.stop().unwrap();
    home.remove().unwrap();
}
