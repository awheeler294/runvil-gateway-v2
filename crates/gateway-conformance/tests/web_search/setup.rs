//! The fake search provider and Gateway each test of `web_search` starts,
//! and the helpers that read their answers.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::http::{RawResponse, exchange, post, request};
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::provider::{self, ProviderConfig, SearchConfig};
use gateway_fakes::record::{self, RequestRecord};
use serde_json::Value;

/// The search provider's key.
pub(super) const SEARCH_KEY: &str = "BSA-web-search-outside-7777";

/// The Gateway's key.
pub(super) const KEY: &str = "web-search-gateway-key-0123456789";

/// The route.
const ROUTE: &str = "/v1/tools/web_search";

/// A test's fake provider (in a home of its own, so its record of the
/// key is not in the Gateway's home) and Gateway.
pub(super) struct Setup {
    probe: TestHome,
    pub(super) fake: FakeServer,
    pub(super) home: TestHome,
    gateway: RunningGateway,
    pub(super) found: Discovery,
}

impl Setup {
    /// The fake answering `results`, and a Gateway whose settings file
    /// ends with `section`, where `{fake}` is the fake's address.
    pub(super) fn new(test: &str, results: Vec<Value>, section: &str) -> Self {
        let config = ProviderConfig {
            search: SearchConfig {
                results,
                ..SearchConfig::default()
            },
            ..ProviderConfig::default()
        };
        Self::with(test, &config, section)
    }

    /// The fake answering by `config`, and a Gateway whose settings file
    /// ends with `section`, where `{fake}` is the fake's address.
    pub(super) fn with(test: &str, config: &ProviderConfig, section: &str) -> Self {
        let probe = TestHome::new(&format!("{test}_provider")).unwrap();
        let root = probe.root().join("provider");
        fs::create_dir_all(&root).unwrap();
        provider::write_config(&root, config).unwrap();
        let fake = FakeServer::start(&fake_exe("fake-provider").unwrap(), &root).unwrap();
        let home = TestHome::new(test).unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        let section = section.replace("{fake}", &format!("{}/res/v1", fake.url()));
        fs::write(
            &settings,
            format!(
                "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"{KEY}\"\n\n\
                 [hf]\nbase_url = \"{NO_HF}\"\n{section}"
            ),
        )
        .unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        Self {
            probe,
            fake,
            home,
            gateway,
            found,
        }
    }

    fn fake_root(&self) -> PathBuf {
        self.probe.root().join("provider")
    }

    /// The fake answers by `config` from now on.
    pub(super) fn provide(&self, config: &ProviderConfig) {
        provider::write_config(&self.fake_root(), config).unwrap();
    }

    /// The requests the fake received.
    pub(super) fn sent(&self) -> Vec<RequestRecord> {
        record::requests(&self.fake_root()).unwrap()
    }

    /// A search with `body` and `headers`.
    pub(super) fn search(&self, headers: &[&str], body: &Value) -> RawResponse {
        post(self.found.port, ROUTE, headers, &body.to_string()).unwrap()
    }

    /// A search with the Gateway's key.
    pub(super) fn search_keyed(&self, body: &Value) -> RawResponse {
        let bearer = self.found.bearer();
        self.search(&[&bearer], body)
    }

    /// `method path` with the key and, when given, a JSON `body`.
    pub(super) fn send(&self, method: &str, path: &str, body: Option<&Value>) -> RawResponse {
        let port = self.found.port;
        let mut text = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\n",
            self.found.bearer()
        );
        match body {
            Some(body) => {
                let body = body.to_string();
                write!(
                    text,
                    "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
            None => text.push_str("Content-Length: 0\r\n\r\n"),
        }
        exchange(port, &text).unwrap()
    }

    /// `path` with `?revision=` the settings' revision now (E-1.2).
    pub(super) fn revised(&self, path: &str) -> String {
        let dirty = request(
            self.found.port,
            "GET",
            "/admin/config-dirty",
            &[&self.found.bearer()],
        )
        .unwrap();
        let revision = dirty.json().unwrap()["revision"]
            .as_str()
            .unwrap()
            .to_owned();
        format!("{path}?revision={revision}")
    }

    /// Applies the staged edit, which needs no restart.
    pub(super) fn apply(&self) {
        let path = self.revised("/admin/config-apply");
        let answer = self.send("POST", &path, None);
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.json().unwrap()["restart_required"], false);
    }

    pub(super) fn finish(self) {
        let Self {
            probe,
            fake,
            home,
            gateway,
            ..
        } = self;
        gateway.kill().unwrap();
        fake.stop().unwrap();
        home.remove().unwrap();
        probe.remove().unwrap();
    }
}

/// The section with the key in the file and `more` settings.
pub(super) fn section(more: &str) -> String {
    format!(
        "\n[tools.web_search]\nprovider = \"brave\"\nbase_url = \"{{fake}}\"\n\
         api_key = \"{SEARCH_KEY}\"\n{more}"
    )
}

/// An error answer's status, type, code and message.
pub(super) fn refusal(answer: &RawResponse) -> (u16, String, String, String) {
    let body = answer.json().unwrap();
    let text = |key: &str| body["error"][key].as_str().unwrap_or_default().to_owned();
    (answer.status, text("type"), text("code"), text("message"))
}

/// Every file under `folder`, with its bytes.
pub(super) fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files(&path));
        } else if let Ok(bytes) = fs::read(&path) {
            found.push((path, bytes));
        }
    }
    found
}
