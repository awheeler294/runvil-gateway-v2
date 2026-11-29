//! Online models on OpenAI-style connections, from outside (milestone
//! 15.2, feature 29a): `[[endpoint]]` and `[[model]]` entries written in
//! `gateway.toml` by hand, listed in `GET /v1/models` (S-16.3, S-9.3) and
//! answering `POST /v1/chat/completions` through the fake provider
//! (S-16.6 to S-16.13, S-16.21, S-8.5, S-8.31), with the checks of S-16.9
//! and the load routes' `model_not_local` (S-10.5, S-10.8, S-10.22,
//! S-9.17). Old-style completions and Responses to online models are in
//! `online/routes.rs` (milestone 19.12).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use gateway_conformance::discovery::{Discovery, settings_path, start_live};
    use gateway_conformance::events::EventStream;
    use gateway_conformance::http::{RawResponse, post, request};
    use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
    use gateway_fakes::FakeServer;
    use gateway_fakes::provider::{self, ProviderConfig};
    use gateway_fakes::record::{self, RequestRecord};
    use gateway_fakes::rule::Rule;
    use serde_json::{Value, json};

    pub(crate) const PROVIDER_KEY: &str = "sk-provider-secret";

    /// A test's Gateway and fake provider, dropped provider first.
    pub(crate) struct Setup {
        provider: Option<FakeServer>,
        gateway: RunningGateway,
        pub(crate) found: Discovery,
        home: TestHome,
    }

    impl Setup {
        /// A Gateway with endpoint `fake` at the fake provider (with `key_line`
        /// in its entry) and the models `models` (TOML), the provider set up by
        /// `config`, and `extra` settings.
        pub(crate) fn new(
            test: &str,
            config: &ProviderConfig,
            key_line: &str,
            extra: &str,
        ) -> Self {
            let home = TestHome::new(test).unwrap();
            let root = home.root().join("provider");
            fs::create_dir_all(&root).unwrap();
            provider::write_config(&root, config).unwrap();
            let provider = FakeServer::start(&fake_exe("fake-provider").unwrap(), &root).unwrap();
            let settings = settings_path(&home);
            fs::create_dir_all(settings.parent().unwrap()).unwrap();
            fs::write(
            &settings,
            format!(
                "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"gateway-key\"\n\n\
                 [hf]\nbase_url = \"{NO_HF}\"\n\n{extra}\n\
                 [[endpoint]]\nid = \"fake\"\nbase_url = \"{}/v1/\"\n{key_line}\nheaders = {{ \"X-Endpoint\" = \"yes\" }}\n\n\
                 [[model]]\nname = \"fake/chat\"\nupstream = \"real-model-1\"\ndescription = \"A chat model\"\n\
                 context = 128000\nthinking = \"switchable\"\nendpoints = [\"fake\"]\nprovider = \"openai\"\n\
                 effort_levels = [\"low\", \"high\"]\n\n\
                 [[model]]\nname = \"fake/embed\"\nkind = \"embedding\"\ncontext = 8192\nendpoints = [\"fake\"]\n\n\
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

        /// Makes the fake provider answer by `rules` from now on.
        fn provide(&self, rules: Vec<Rule>) {
            let config = ProviderConfig {
                rules,
                ..ProviderConfig::default()
            };
            provider::write_config(&self.home.root().join("provider"), &config).unwrap();
        }

        /// The requests the fake provider received.
        pub(crate) fn sent(&self) -> Vec<RequestRecord> {
            record::requests(&self.home.root().join("provider")).unwrap()
        }

        fn chat(&self, headers: &[&str], body: &Value) -> RawResponse {
            post(
                self.found.port,
                "/v1/chat/completions",
                headers,
                &body.to_string(),
            )
            .unwrap()
        }

        pub(crate) fn finish(self) {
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

    pub(crate) fn key_line() -> String {
        format!("api_key = \"{PROVIDER_KEY}\"")
    }

    /// An error answer's status, type, code and message.
    pub(crate) fn refusal(answer: &RawResponse) -> (u16, String, String, String) {
        let body = answer.json().unwrap();
        let text = |key: &str| body["error"][key].as_str().unwrap_or_default().to_owned();
        (answer.status, text("type"), text("code"), text("message"))
    }

    #[test]
    fn s16_3_s9_3_c5_1_online_models_are_listed_without_asking_the_provider() {
        let setup = Setup::new(
            "s16_3_online_models_listed",
            &ProviderConfig::default(),
            &key_line(),
            "",
        );
        for headers in [vec![setup.found.bearer()], vec![]] {
            let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
            let list = request(setup.found.port, "GET", "/v1/models", &headers).unwrap();
            assert_eq!(list.status, 200, "{}", list.text());
            let list = list.json().unwrap();
            let entry = list["data"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["id"] == "fake/chat")
                .unwrap()
                .clone();
            assert_eq!(entry["object"], "model");
            assert_eq!(entry["owned_by"], "fake");
            assert_eq!(entry["kind"], "chat");
            assert_eq!(entry["description"], "A chat model");
            assert_eq!(entry["context"], 128_000);
            assert_eq!(entry["thinking"], "switchable");
            assert_eq!(entry["provider"], "openai");
            assert_eq!(entry["effort_levels"], json!(["low", "high"]));
            assert!(entry["created"].is_u64());
            let embed = list["data"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["id"] == "fake/embed");
            assert_eq!(embed.unwrap()["kind"], "embedding");
        }
        assert!(setup.sent().is_empty());
        setup.finish();
    }

    #[test]
    fn s16_6_s16_7_s16_8_s16_11_c5_1_a_chat_is_passed_on_unchanged() {
        let setup = Setup::new(
            "s16_6_a_chat_is_passed_on",
            &ProviderConfig::default(),
            &key_line(),
            "",
        );
        let bearer = setup.found.bearer();
        let body = json!({"model": "fake/chat", "messages": [{"role": "user", "content": "hi"}],
        "trim_context": true, "cancel_token": "c1", "n": 1, "logprobs": false, "seed": 5});
        let answer = setup.chat(&[&bearer, "X-Caller: mine"], &body);
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert!(
            answer
                .header("content-type")
                .unwrap()
                .starts_with("application/json")
        );
        assert!(answer.header("x-provider-own").is_none());
        // The provider's own body, byte for byte: its `model` is the upstream's.
        assert_eq!(answer.json().unwrap()["model"], "real-model-1");
        let sent = setup.sent();
        assert_eq!(sent.len(), 1);
        let request = &sent[0];
        assert_eq!(request.path(), "/v1/chat/completions");
        assert_eq!(
            request.header("authorization"),
            Some(format!("Bearer {PROVIDER_KEY}").as_str())
        );
        assert_eq!(request.header("x-endpoint"), Some("yes"));
        assert_eq!(request.header("content-type"), Some("application/json"));
        assert!(request.header("x-caller").is_none());
        assert!(!request.body.contains("gateway-key"));
        // `model` replaced, S-8.17's fields removed, the rest unchanged in order.
        assert_eq!(
            request.body,
            json!({"model": "real-model-1", "messages": [{"role": "user", "content": "hi"}],
            "trim_context": true, "n": 1, "logprobs": false, "seed": 5})
            .to_string()
        );
        // A streamed chat comes back as the provider's event stream.
        let streamed = json!({"model": "fake/chat", "stream": true, "messages": []});
        let mut events = EventStream::post(
            setup.found.port,
            "/v1/chat/completions",
            &[&bearer],
            &streamed.to_string(),
        )
        .unwrap();
        let head = events.head();
        assert_eq!(head.status, 200);
        assert_eq!(head.header("content-type"), Some("text/event-stream"));
        assert_eq!(head.header("cache-control"), Some("no-cache"));
        assert_eq!(head.header("x-accel-buffering"), Some("no"));
        let first = events.next_block(Duration::from_secs(10)).unwrap().unwrap();
        assert!(first.contains("\"content\":\"Hello.\""), "{first}");
        let done = events.next_block(Duration::from_secs(10)).unwrap().unwrap();
        assert_eq!(done.trim(), "data: [DONE]");
        setup.finish();
    }

    #[test]
    #[rustfmt::skip]
    fn s16_9_s3_7_s5_2_s5_10_s5_8_s16_5_checks_come_first_in_order() {
        let setup = Setup::new(
            "s16_9_checks_in_order",
            &ProviderConfig::default(),
            &key_line(),
            "",
        );
        let bearer = setup.found.bearer();
        let key = [bearer.as_str()];
        let user = json!([{"role": "user", "content": "hi"}]);
        let cases: [(bool, Value, u16, &str, &str); 14] = [
            (true, json!({"model": "nope", "n": "x", "messages": user}), 400, "malformed_request", "n: must be a whole number"),
            (true, json!({"model": "nope", "n": 2, "messages": user}), 404, "model_not_found", "The model `nope` does not exist."),
            (true, json!({"model": "fake/chat", "n": 1e20}), 400, "malformed_request", "n: must be at most 128"),
            (true, json!({"model": "fake/chat", "n": 9_223_372_036_854_775_808_u64}), 400, "malformed_request", "n: must be at most 128"),
            (true, json!({"model": "fake/chat", "n": "x", "messages": user}), 400, "malformed_request", "n: must be a whole number"),
            (true, json!({"model": "fake/chat", "n": 2.5}), 400, "malformed_request", "n: must be a whole number, not a fraction"),
            (true, json!({"model": "fake/chat", "n": 0, "logprobs": true}), 400, "malformed_request", "n: must be at least 1"),
            (true, json!({"model": "fake/chat", "n": 129}), 400, "malformed_request", "n: must be at most 128"),
            (true, json!({"model": "fake/chat", "logprobs": true}), 400, "unsupported_parameter", "logprobs is not supported for chat completions."),
            (true, json!({"model": "fake/chat", "top_logprobs": 0}), 400, "unsupported_parameter", "top_logprobs is not supported for chat completions."),
            (false, json!({"model": "fake/chat", "n": 2}), 401, "unauthorized", "Online models need the Gateway's API key: send Authorization: Bearer <key>."),
            (true, json!({"model": "fake/chat", "n": " 2 ", "stream": true}), 400, "unsupported_parameter", "n > 1 is not supported for external provider chat completions."),
            (true, json!({"model": "fake/chat", "messages": [{"role": "user", "content": [{"type": "file"}]}]}), 400, "unsupported_parameter", "Message content parts of type 'file' are not supported."),
            (true, json!({"model": "fake/embed", "messages": user}), 400, "kind_mismatch", "The model `fake/embed` is a embedding model; this route needs a chat model."),
        ];
        for (keyed, body, status, code, message) in cases {
            let answer = setup.chat(if keyed { &key } else { &[] }, &body);
            let (got, _, got_code, got_message) = refusal(&answer);
            assert_eq!(
                (got, got_code.as_str(), got_message.as_str()),
                (status, code, message),
                "{body}"
            );
        }
        let n = setup.chat(&key, &json!({"model": "fake/chat", "n": 2}));
        assert_eq!(n.json().unwrap()["error"]["param"], "n");
        assert!(
            setup.sent().is_empty(),
            "nothing is sent before the checks pass"
        );
        setup.finish();
    }

    #[test]
    fn s16_21_s8_31_c11_2_provider_errors_keep_their_status_and_wait() {
        let config = ProviderConfig {
            rules: vec![
                Rule::new(
                    "/v1/chat",
                    429,
                    "{\"error\": {\"message\": \"slow\\ndown\"}}",
                )
                .header("Retry-After", "7")
                .times(1),
                Rule::new("/v1/chat", 503, "overloaded").times(1),
                Rule::new("/v1/chat", 401, "{\"error\": {\"message\": \"bad key\"}}").times(1),
            ],
            ..ProviderConfig::default()
        };
        let setup = Setup::new("s16_21_provider_errors", &config, &key_line(), "");
        let bearer = setup.found.bearer();
        let body = json!({"model": "fake/chat", "messages": []});
        let limited = setup.chat(&[&bearer], &body);
        assert_eq!(limited.header("retry-after"), Some("7"));
        assert_eq!(
            refusal(&limited),
            (
                429,
                "rate_limit_error".into(),
                "upstream_rate_limited".into(),
                "slow down".into()
            )
        );
        let busy = setup.chat(&[&bearer], &body);
        assert_eq!(
            refusal(&busy),
            (
                503,
                "server_error".into(),
                "upstream_error".into(),
                "overloaded".into()
            )
        );
        let refused = setup.chat(&[&bearer], &body);
        assert_eq!(
            refusal(&refused),
            (
                401,
                "authentication_error".into(),
                "upstream_client_error".into(),
                "bad key".into()
            )
        );
        // The provider's own refusal is not a challenge for the Gateway's key.
        assert!(refused.header("www-authenticate").is_none());
        setup.finish();
    }

    #[test]
    fn s16_21_a_provider_that_cannot_be_reached_is_502() {
        let mut setup = Setup::new(
            "s16_21_unreachable",
            &ProviderConfig::default(),
            &key_line(),
            "",
        );
        setup.provider.take().unwrap().stop().unwrap();
        let answer = setup.chat(&[&setup.found.bearer()], &json!({"model": "fake/chat"}));
        let (status, kind, code, message) = refusal(&answer);
        assert_eq!(
            (status, kind.as_str(), code.as_str()),
            (502, "server_error", "upstream_connect")
        );
        assert!(
            message.starts_with("could not reach the provider for model fake/chat: "),
            "{message}"
        );
        setup.finish();
    }

    #[test]
    fn s16_12_a_redirect_elsewhere_never_carries_the_key() {
        let setup = Setup::new(
            "s16_12_redirect_elsewhere",
            &ProviderConfig::default(),
            &key_line(),
            "",
        );
        // The same server, outside the endpoint's path: another place.
        let url = setup.provider.as_ref().unwrap().url();
        let moved = Rule::new("/v1/chat", 307, "")
            .header("Location", &format!("{url}/other/chat/completions"))
            .times(1);
        setup.provide(vec![moved]);
        let answer = setup.chat(
            &[&setup.found.bearer()],
            &json!({"model": "fake/chat", "messages": []}),
        );
        assert_eq!(answer.status, 200, "{}", answer.text());
        let sent = setup.sent();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].header("authorization").is_some());
        assert_eq!(sent[1].path(), "/other/chat/completions");
        assert!(sent[1].header("authorization").is_none());
        assert!(sent[1].header("x-endpoint").is_none());
        assert!(sent[1].body.contains("real-model-1"));
        setup.finish();
    }

    #[test]
    fn s16_12_s16_24_a_redirect_to_a_forbidden_address_is_refused() {
        let setup = Setup::new(
            "s16_12_redirect_forbidden",
            &ProviderConfig::default(),
            &key_line(),
            "",
        );
        let bearer = setup.found.bearer();
        let body = json!({"model": "fake/chat", "messages": []});
        // A cloud metadata address.
        let metadata = Rule::new("/v1/chat", 307, "")
            .header("Location", "http://169.254.169.254/latest/meta-data")
            .times(1);
        setup.provide(vec![metadata]);
        let answer = setup.chat(&[&bearer], &body);
        let (status, _, code, message) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (502, "upstream_connect"),
            "{message}"
        );
        assert!(message.starts_with("could not reach the provider for model fake/chat: "));
        // Another server on this computer than the one written by hand.
        let elsewhere = ProviderConfig {
            redirect_elsewhere: true,
            ..ProviderConfig::default()
        };
        provider::write_config(&setup.home.root().join("provider"), &elsewhere).unwrap();
        let answer = setup.chat(&[&bearer], &body);
        assert_eq!(refusal(&answer).2, "upstream_connect");
        assert_eq!(
            setup.sent().len(),
            2,
            "nothing is sent past either redirect"
        );
        setup.finish();
    }

    #[test]
    fn s16_13_an_endpoint_without_a_key_sends_no_key_header() {
        let setup = Setup::new("s16_13_no_key", &ProviderConfig::default(), "", "");
        let answer = setup.chat(
            &[&setup.found.bearer()],
            &json!({"model": "fake/chat", "messages": []}),
        );
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert!(setup.sent()[0].header("authorization").is_none());
        setup.finish();
    }

    #[test]
    fn s8_5_s16_10_a_provider_whose_headers_are_late_is_504() {
        let config = ProviderConfig {
            delay_ms: 4000,
            ..ProviderConfig::default()
        };
        let setup = Setup::new(
            "s8_5_online_late_headers",
            &config,
            &key_line(),
            "[timeouts]\nfirst_token_seconds = 1\n",
        );
        let answer = setup.chat(&[&setup.found.bearer()], &json!({"model": "fake/chat"}));
        let (status, _, code, _) = refusal(&answer);
        assert_eq!((status, code.as_str()), (504, "first_token_timeout"));
        setup.finish();
    }

    #[test]
    fn s10_5_s10_8_s10_22_s9_17_s10_28_load_routes_refuse_an_online_model() {
        let setup = Setup::new(
            "s10_5_model_not_local",
            &ProviderConfig::default(),
            &key_line(),
            "",
        );
        let bearer = setup.found.bearer();
        let body = json!({"model": "fake/chat"}).to_string();
        let nothing = "`fake/chat` is an online model; there is nothing to load or unload";
        let local_only = "`fake/chat` is an online model; this route is only for local models";
        for path in ["/admin/load-model", "/admin/unload-model"] {
            let answer = post(setup.found.port, path, &[&bearer], &body).unwrap();
            assert_eq!(
                refusal(&answer),
                (
                    400,
                    "invalid_request_error".into(),
                    "model_not_local".into(),
                    nothing.into()
                ),
                "{path}"
            );
        }
        for path in [
            "/admin/load-progress?model=fake/chat",
            "/admin/model-info?model=fake/chat",
        ] {
            let answer = request(setup.found.port, "GET", path, &[&bearer]).unwrap();
            assert_eq!(
                refusal(&answer),
                (
                    400,
                    "invalid_request_error".into(),
                    "model_not_local".into(),
                    local_only.into()
                ),
                "{path}"
            );
        }
        assert!(setup.sent().is_empty());
        setup.finish();
    }
}

#[cfg(test)]
#[path = "online/routes.rs"]
mod routes;
