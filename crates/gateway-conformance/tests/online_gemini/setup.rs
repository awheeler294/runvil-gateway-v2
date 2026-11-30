//! The Gateway and fake Google each test of `online_gemini` starts, and
//! the helpers that read their answers.

use std::fs;
use std::time::Duration;

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::events::EventStream;
use gateway_conformance::http::{RawResponse, post};
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::provider::{self, GeminiConfig, ProviderConfig};
use gateway_fakes::record::{self, RequestRecord};
use gateway_fakes::rule::Rule;
use serde_json::{Value, json};

pub(super) const PROVIDER_KEY: &str = "AIza-provider-secret";

/// The path a plain chat to `google/chat` is sent to.
pub(super) const PLAIN_PATH: &str = "/v1beta/models/gemini-up-1:generateContent";

/// The path a streamed chat to `google/chat` is sent to.
pub(super) const STREAM_PATH: &str = "/v1beta/models/gemini-up-1:streamGenerateContent";

/// A test's Gateway and fake Google, dropped provider first.
pub(super) struct Setup {
    pub(super) provider: Option<FakeServer>,
    gateway: RunningGateway,
    pub(super) found: Discovery,
    pub(super) home: TestHome,
}

impl Setup {
    /// A Gateway with the connection `google` at the fake provider, its
    /// entry with `endpoint` lines added, serving the model `google/chat`;
    /// the fake answering by `config`; `extra` settings, `PROVIDER` in them
    /// standing for the fake's address.
    pub(super) fn new(test: &str, config: &GeminiConfig, endpoint: &str, extra: &str) -> Self {
        let home = TestHome::new(test).unwrap();
        let root = home.root().join("provider");
        fs::create_dir_all(&root).unwrap();
        let provider = FakeServer::start(&fake_exe("fake-provider").unwrap(), &root).unwrap();
        let extra = extra.replace("PROVIDER", &provider.url());
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(
            &settings,
            format!(
                "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"gateway-key\"\n\
                 log_level = \"debug\"\n\n[hf]\nbase_url = \"{NO_HF}\"\n\n{extra}\n\
                 [[endpoint]]\nid = \"google\"\nprotocol = \"gemini\"\nbase_url = \"{}/v1beta\"\n\
                 {endpoint}\n\n\
                 [[model]]\nname = \"google/chat\"\nupstream = \"gemini-up-1\"\ncontext = 128000\n\
                 endpoints = [\"google\"]\n\n\
                 [[profile]]\nname = \"default\"\nmodels = []\n",
                provider.url()
            ),
        )
        .unwrap();
        gateway_conformance::select_profile(&settings, "default").unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        let setup = Self {
            provider: Some(provider),
            gateway,
            found,
            home,
        };
        setup.answer(config);
        setup
    }

    /// The usual setup: the key and an `X-Endpoint` header.
    pub(super) fn keyed(test: &str, config: &GeminiConfig, extra: &str) -> Self {
        let lines =
            format!("api_key = \"{PROVIDER_KEY}\"\nheaders = {{ \"X-Endpoint\" = \"yes\" }}");
        Self::new(test, config, &lines, extra)
    }

    /// Makes the fake answer by `config` from now on.
    pub(super) fn answer(&self, config: &GeminiConfig) {
        let config = ProviderConfig {
            gemini: config.clone(),
            ..ProviderConfig::default()
        };
        provider::write_config(&self.home.root().join("provider"), &config).unwrap();
    }

    /// Makes the fake answer by `rules` (before its Gemini mode).
    pub(super) fn provide(&self, rules: Vec<Rule>) {
        let config = ProviderConfig {
            rules,
            ..ProviderConfig::default()
        };
        provider::write_config(&self.home.root().join("provider"), &config).unwrap();
    }

    /// The requests the fake received.
    pub(super) fn sent(&self) -> Vec<RequestRecord> {
        record::requests(&self.home.root().join("provider")).unwrap()
    }

    pub(super) fn chat(&self, headers: &[&str], body: &Value) -> RawResponse {
        post(
            self.found.port,
            "/v1/chat/completions",
            headers,
            &body.to_string(),
        )
        .unwrap()
    }

    /// A streamed chat's answer head and every block of its body
    /// (keep-alive comments left out), each read within 10 seconds.
    pub(super) fn stream(&self, body: &Value) -> (RawResponse, Vec<String>) {
        let mut events = EventStream::post(
            self.found.port,
            "/v1/chat/completions",
            &[&self.found.bearer()],
            &body.to_string(),
        )
        .unwrap();
        let head = events.head().clone();
        let mut blocks = Vec::new();
        while let Some(block) = events.next_block(Duration::from_secs(10)).unwrap() {
            if !block.starts_with(':') {
                blocks.push(block);
            }
        }
        (head, blocks)
    }

    pub(super) fn finish(self) {
        let Self {
            provider,
            gateway,
            home,
            ..
        } = self;
        gateway.kill().unwrap();
        if let Some(provider) = provider {
            provider.stop().unwrap();
        }
        home.remove().unwrap();
    }
}

/// A plain chat to `google/chat` saying "hi".
pub(super) fn hi() -> Value {
    json!({"model": "google/chat", "messages": [{"role": "user", "content": "hi"}]})
}

/// A streamed chat to `google/chat` saying "hi".
pub(super) fn streamed() -> Value {
    json!({"model": "google/chat", "stream": true,
        "messages": [{"role": "user", "content": "hi"}]})
}

/// An error answer's status, type, code and message.
pub(super) fn refusal(answer: &RawResponse) -> (u16, String, String, String) {
    let body = answer.json().unwrap();
    let text = |key: &str| body["error"][key].as_str().unwrap_or_default().to_owned();
    (answer.status, text("type"), text("code"), text("message"))
}

/// A block's JSON data.
pub(super) fn data(block: &str) -> Value {
    let text = block
        .strip_prefix("data: ")
        .unwrap_or_else(|| panic!("{block}"));
    serde_json::from_str(text).unwrap_or_else(|_| panic!("{block}"))
}

/// The answer the fake gives with thoughts, text split inside
/// characters, and two function calls.
pub(super) fn rich() -> GeminiConfig {
    GeminiConfig {
        thoughts: vec!["Let me ".to_owned(), "think.".to_owned()],
        text: vec!["Hé".to_owned(), "😀 there".to_owned()],
        calls: vec![
            json!({"name": "get_weather", "args": {"city": "Paris"}}),
            json!({"name": "get_time", "args": {}}),
        ],
        prompt_tokens: 12,
        output_tokens: 34,
        ..GeminiConfig::default()
    }
}
