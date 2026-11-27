//! Web search from outside (milestone 16.27, feature 31): `POST
//! /v1/tools/web_search` (C-6.1, C-6.2, S-23.8, S-23.9) answered through
//! the fake online provider, which stands in for Brave Search at a
//! `base_url` written in `[tools.web_search]` (never the real Brave). The
//! 404 without the section, the 400 for a bad request, the 503 with no key,
//! a search answered by the fake, keyless use from this computer (S-3.2)
//! and the refusal of another website (S-3.18), and a section and key set
//! up by a staged edit taking effect at apply (S-2.9), with the key
//! reaching the fake and nowhere else (S-3.15). The provider's failures
//! are milestone 16.28's.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::fs;
    use std::path::{Path, PathBuf};

    use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
    use gateway_conformance::http::{RawResponse, exchange, post, request};
    use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
    use gateway_fakes::FakeServer;
    use gateway_fakes::provider::{self, ProviderConfig, SearchConfig};
    use gateway_fakes::record::{self, RequestRecord};
    use serde_json::{Value, json};

    /// The search provider's key.
    const SEARCH_KEY: &str = "BSA-web-search-outside-7777";

    /// The Gateway's key.
    const KEY: &str = "web-search-gateway-key-0123456789";

    /// The route.
    const ROUTE: &str = "/v1/tools/web_search";

    /// A test's fake provider (in a home of its own, so its record of the
    /// key is not in the Gateway's home) and Gateway.
    struct Setup {
        probe: TestHome,
        fake: FakeServer,
        home: TestHome,
        gateway: RunningGateway,
        found: Discovery,
    }

    impl Setup {
        /// The fake answering `results`, and a Gateway whose settings file
        /// ends with `section`, where `{fake}` is the fake's address.
        fn new(test: &str, results: Vec<Value>, section: &str) -> Self {
            let probe = TestHome::new(&format!("{test}_provider")).unwrap();
            let root = probe.root().join("provider");
            fs::create_dir_all(&root).unwrap();
            let config = ProviderConfig {
                search: SearchConfig { results },
                ..ProviderConfig::default()
            };
            provider::write_config(&root, &config).unwrap();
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

        /// The requests the fake received.
        fn sent(&self) -> Vec<RequestRecord> {
            record::requests(&self.fake_root()).unwrap()
        }

        /// A search with `body` and `headers`.
        fn search(&self, headers: &[&str], body: &Value) -> RawResponse {
            post(self.found.port, ROUTE, headers, &body.to_string()).unwrap()
        }

        /// A search with the Gateway's key.
        fn search_keyed(&self, body: &Value) -> RawResponse {
            let bearer = self.found.bearer();
            self.search(&[&bearer], body)
        }

        /// `method path` with the key and, when given, a JSON `body`.
        fn send(&self, method: &str, path: &str, body: Option<&Value>) -> RawResponse {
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
        fn revised(&self, path: &str) -> String {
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
        fn apply(&self) {
            let path = self.revised("/admin/config-apply");
            let answer = self.send("POST", &path, None);
            assert_eq!(answer.status, 200, "{}", answer.text());
            assert_eq!(answer.json().unwrap()["restart_required"], false);
        }

        fn finish(self) {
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
    fn section(more: &str) -> String {
        format!(
            "\n[tools.web_search]\nprovider = \"brave\"\nbase_url = \"{{fake}}\"\n\
             api_key = \"{SEARCH_KEY}\"\n{more}"
        )
    }

    /// An error answer's status, type, code and message.
    fn refusal(answer: &RawResponse) -> (u16, String, String, String) {
        let body = answer.json().unwrap();
        let text = |key: &str| body["error"][key].as_str().unwrap_or_default().to_owned();
        (answer.status, text("type"), text("code"), text("message"))
    }

    /// Every file under `folder`, with its bytes.
    fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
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

    #[test]
    fn c6_2_s23_8_c11_2_without_the_section_the_route_is_404_not_found() {
        let setup = Setup::new("c6_2_s23_8_without_the_section_404", Vec::new(), "");
        let bearer = setup.found.bearer();
        for headers in [vec![bearer.as_str()], vec![]] {
            let answer = setup.search(&headers, &json!({"query": "rust"}));
            let (status, kind, code, message) = refusal(&answer);
            assert_eq!(
                (status, kind.as_str(), code.as_str()),
                (404, "invalid_request_error", "not_found"),
                "{}",
                answer.text()
            );
            assert!(message.starts_with("web_search: "), "{message}");
        }
        assert!(setup.sent().is_empty());
        setup.finish();
    }

    #[test]
    fn c6_2_s23_9_a_blank_query_is_400_malformed_request() {
        let setup = Setup::new("c6_2_a_blank_query_is_400", Vec::new(), &section(""));
        for body in [
            json!({"query": "   "}),
            json!({"query": "x".repeat(513)}),
            json!({"query": "x", "freshness": "yesterday"}),
            json!({"query": "x", "safesearch": "maybe"}),
            json!({"query": "x", "country": "USA"}),
            json!({"query": "x", "search_lang": "e"}),
            json!({"query": "x", "include_domains": ["https://a.example"]}),
            json!({"query": "x", "exclude_domains": ["a.example/path"]}),
            json!({"query": "x", "pages": 2}),
        ] {
            let answer = setup.search_keyed(&body);
            let (status, _, code, message) = refusal(&answer);
            assert_eq!(
                (status, code.as_str()),
                (400, "malformed_request"),
                "{body}"
            );
            assert!(message.starts_with("web_search: "), "{message}");
        }
        assert!(setup.sent().is_empty(), "the provider was asked");
        setup.finish();
    }

    #[test]
    fn s23_9_c11_2_with_no_key_the_route_is_503_upstream_unavailable() {
        let setup = Setup::new(
            "s23_9_with_no_key_503",
            Vec::new(),
            "\n[tools.web_search]\nprovider = \"brave\"\nbase_url = \"{fake}\"\n",
        );
        let answer = setup.search_keyed(&json!({"query": "rust"}));
        assert_eq!(
            refusal(&answer),
            (
                503,
                "server_error".to_owned(),
                "upstream_unavailable".to_owned(),
                "web_search: no API key is set for the search provider".to_owned()
            )
        );
        assert!(setup.sent().is_empty());
        setup.finish();
    }

    #[test]
    fn s23_9_c6_1_s3_15_a_search_is_answered_through_the_provider_with_its_key() {
        let results = vec![
            json!({"url": "https://news.example/a?utm_source=feed&id=1"}),
            json!({"url": "javascript:alert(1)"}),
            json!({"url": "https://news.example/b"}),
            json!({"url": "https://news.example/c"}),
            json!({"url": "https://other.example/d"}),
        ];
        let setup = Setup::new(
            "s23_9_c6_1_a_search_is_answered",
            results,
            &section("default_safesearch = \"moderate\"\n"),
        );
        let answer = setup.search_keyed(&json!({
            "query": "  rust news  ", "count": 3, "freshness": "pw", "country": "DE",
            "search_lang": "de"
        }));
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.header("content-type"), Some("application/json"));
        let item = |url: &str, site: &str| {
            json!({"title": "", "url": url, "description": "", "site_name": site,
                   "extra_snippets": []})
        };
        assert_eq!(
            answer.json().unwrap(),
            json!({"query": "rust news", "results": [
                item("https://news.example/a?id=1", "news.example"),
                item("https://news.example/b", "news.example"),
                item("https://other.example/d", "other.example"),
            ]})
        );
        assert!(!answer.text().contains(SEARCH_KEY));
        let sent = setup.sent();
        assert_eq!(sent.len(), 1, "asked once");
        assert_eq!(sent[0].method, "GET");
        assert_eq!(
            sent[0].target,
            "/res/v1/web/search?q=rust+news&count=9&freshness=pw&safesearch=moderate&country=DE&search_lang=de"
        );
        assert_eq!(sent[0].header("x-subscription-token"), Some(SEARCH_KEY));
        // The Gateway's own key and the caller's headers are not passed on.
        assert!(sent[0].header("authorization").is_none());
        assert!(!sent[0].headers.values().any(|value| value.contains(KEY)));
        let log = fs::read_to_string(log_path(&setup.home)).unwrap_or_default();
        assert!(!log.contains(SEARCH_KEY), "{log}");
        setup.finish();
    }

    #[test]
    fn s23_9_the_provider_is_never_asked_for_more_than_20_results() {
        // Owner question 1, answered as recommended for now: the fake, like
        // Brave, refuses a count above 20.
        let results = (0..30)
            .map(|n| json!({"url": format!("https://site{n}.example/")}))
            .collect();
        let setup = Setup::new(
            "s23_9_never_more_than_20",
            results,
            &section("max_count = 255\n"),
        );
        let answer = setup.search_keyed(&json!({"query": "rust", "count": 100}));
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(
            answer.json().unwrap()["results"].as_array().unwrap().len(),
            30
        );
        assert!(
            setup.sent()[0].target.ends_with("&count=20"),
            "{}",
            setup.sent()[0].target
        );
        setup.finish();
    }

    #[test]
    fn s3_2_s3_18_c6_1_keyless_from_this_computer_refused_from_another_website() {
        let results = vec![json!({"url": "https://a.example/"})];
        let setup = Setup::new("s3_2_s3_18_web_search_keyless", results, &section(""));
        let body = json!({"query": "rust"});
        // A program on this computer, no key (S-3.2).
        for headers in [&[][..], &["Sec-Fetch-Site: none"][..]] {
            let answer = setup.search(headers, &body);
            assert_eq!(answer.status, 200, "{headers:?}: {}", answer.text());
        }
        let asked = setup.sent().len();
        // Another website, with or without the key (S-3.18).
        let bearer = setup.found.bearer();
        for credential in [vec![], vec![bearer.as_str()]] {
            for origin in ["Origin: http://evil.example", "Origin: null"] {
                let mut headers = credential.clone();
                headers.push(origin);
                let answer = setup.search(&headers, &body);
                let (status, _, code, _) = refusal(&answer);
                assert_eq!((status, code.as_str()), (403, "origin_not_allowed"));
            }
        }
        // A browser's cross-site request with no key (S-3.2).
        let answer = setup.search(&["Sec-Fetch-Site: cross-site"], &body);
        assert_eq!(answer.status, 401, "{}", answer.text());
        assert_eq!(
            setup.sent().len(),
            asked,
            "a refused request reached the provider"
        );
        // The page's own address is the Gateway's: let through.
        let own = format!("Origin: http://127.0.0.1:{}", setup.found.port);
        assert_eq!(setup.search(&[&own], &body).status, 200);
        setup.finish();
    }

    #[test]
    fn s23_8_s2_9_s2_13_s3_15_a_section_and_key_staged_take_effect_at_apply_and_the_key_stays_hidden()
     {
        let results = vec![json!({"url": "https://a.example/"})];
        let setup = Setup::new("s23_8_s2_9_section_and_key_at_apply", results, "");
        let body = json!({"query": "rust"});
        assert_eq!(setup.search_keyed(&body).status, 404);
        let address = format!("{}/res/v1", setup.fake.url());
        let path = setup.revised("/admin/settings/tools.web_search");
        let staged = setup.send(
            "PUT",
            &path,
            Some(&json!({"provider": "brave", "base_url": address})),
        );
        assert_eq!(staged.status, 200, "{}", staged.text());
        // Staged only: nothing changes before the apply.
        assert_eq!(setup.search_keyed(&body).status, 404);
        setup.apply();
        assert_eq!(
            refusal(&setup.search_keyed(&body)).2,
            "upstream_unavailable"
        );
        let path = setup.revised("/admin/secrets/tools.web_search.api_key");
        let keyed = setup.send("PUT", &path, Some(&json!({"value": SEARCH_KEY})));
        assert_eq!(keyed.status, 200, "{}", keyed.text());
        assert_eq!(
            refusal(&setup.search_keyed(&body)).2,
            "upstream_unavailable"
        );
        setup.apply();
        let answer = setup.search_keyed(&body);
        assert_eq!(answer.status, 200, "{}", answer.text());
        let sent = setup.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].header("x-subscription-token"), Some(SEARCH_KEY));
        // Saved encrypted: no answer and no file of the Gateway's home, the
        // log included, holds it.
        let answers = [staged.text(), keyed.text(), answer.text()];
        assert!(answers.iter().all(|text| !text.contains(SEARCH_KEY)));
        for (path, bytes) in files(setup.home.root()) {
            assert!(
                !bytes
                    .windows(SEARCH_KEY.len())
                    .any(|window| window == SEARCH_KEY.as_bytes()),
                "{}",
                path.display()
            );
        }
        setup.finish();
    }
}
