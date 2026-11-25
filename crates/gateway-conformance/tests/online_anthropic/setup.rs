//! The Gateway and fake Anthropic each test of `online_anthropic` starts,
//! and the helpers that read their answers.

use std::fs;
use std::time::Duration;

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::events::EventStream;
use gateway_conformance::http::{RawResponse, post};
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::provider::{self, AnthropicConfig, FakeToolUse, ProviderConfig};
use gateway_fakes::record::{self, RequestRecord};
use gateway_fakes::rule::Rule;
use serde_json::Value;

pub(super) const PROVIDER_KEY: &str = "sk-ant-provider-secret";

/// A test's Gateway and fake Anthropic, dropped provider first.
pub(super) struct Setup {
    pub(super) provider: Option<FakeServer>,
    gateway: RunningGateway,
    pub(super) found: Discovery,
    pub(super) home: TestHome,
}

impl Setup {
    /// A Gateway with the connection `claude` at the fake provider, its
    /// entry with `endpoint` lines added (its `protocol` among them),
    /// serving the model `claude/chat`; the fake answering by `config`;
    /// `extra` settings.
    pub(super) fn new(test: &str, config: &AnthropicConfig, endpoint: &str, extra: &str) -> Self {
        let home = TestHome::new(test).unwrap();
        let root = home.root().join("provider");
        fs::create_dir_all(&root).unwrap();
        let config = ProviderConfig {
            anthropic: config.clone(),
            ..ProviderConfig::default()
        };
        provider::write_config(&root, &config).unwrap();
        let provider = FakeServer::start(&fake_exe("fake-provider").unwrap(), &root).unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(
            &settings,
            format!(
                "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"gateway-key\"\n\
                 log_level = \"debug\"\n\n[hf]\nbase_url = \"{NO_HF}\"\n\n{extra}\n\
                 [[endpoint]]\nid = \"claude\"\nbase_url = \"{}/v1\"\n{endpoint}\n\n\
                 [[model]]\nname = \"claude/chat\"\nupstream = \"claude-up-1\"\ncontext = 200000\n\
                 endpoints = [\"claude\"]\n\n\
                 [[profile]]\nname = \"default\"\nmodels = []\n",
                provider.url()
            ),
        )
        .unwrap();
        gateway_conformance::select_profile(&settings, "default").unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        Self {
            provider: Some(provider),
            gateway,
            found,
            home,
        }
    }

    /// The usual setup: the key and an `X-Endpoint` header.
    pub(super) fn keyed(test: &str, config: &AnthropicConfig, extra: &str) -> Self {
        Self::new(test, config, &endpoint_lines(""), extra)
    }

    /// Makes the fake answer by `rules` (before its Anthropic mode).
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

/// The endpoint's key line and headers, with `more` headers.
pub(super) fn endpoint_lines(more: &str) -> String {
    format!(
        "protocol = \"anthropic\"\napi_key = \"{PROVIDER_KEY}\"\n\
         headers = {{ \"X-Endpoint\" = \"yes\"{more} }}"
    )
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

/// The answer the fake gives with thinking, text split inside
/// characters, and one tool call in two pieces.
pub(super) fn rich() -> AnthropicConfig {
    AnthropicConfig {
        id: "msg_rich".to_owned(),
        thinking: vec!["Let me ".to_owned(), "think.".to_owned()],
        text: vec!["Hé".to_owned(), "😀 there".to_owned()],
        tools: vec![FakeToolUse {
            id: "toolu_1".to_owned(),
            name: "get_weather".to_owned(),
            input_pieces: vec!["{\"city\": \"Pa".to_owned(), "ris\"}".to_owned()],
        }],
        stop_reason: "tool_use".to_owned(),
        input_tokens: 12,
        output_tokens: 34,
        ..AnthropicConfig::default()
    }
}
