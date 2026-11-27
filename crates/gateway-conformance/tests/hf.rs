//! Hugging Face through the Gateway, checked from outside: searching
//! (`GET /admin/hf/search`), a model's page (`GET
//! /admin/hf/model/{owner}/{name}`), in `hf/readme.rs` its model card and,
//! in `hf/versions.rs`, a repo's versions, against the fake Hugging Face
//! named by `[hf] base_url`, with the key, the sign-in cookie and a
//! caller's own token (S-17.4, S-17.5, S-17.13 to S-17.17, S-3.3, S-3.8,
//! S-3.15, C-8.5, C-11.2). In `hf/token_route.rs` (milestone 14.7):
//! saving and clearing the owner's token, staged like any setting and used
//! from the next request after the apply (S-17.8, S-2.25). In
//! `hf/token_check.rs` (milestone 14.8): checking a token (S-17.9,
//! S-17.10). In `hf/relay.rs` (milestone 14.9): the relay's refusals
//! (S-17.11). In `hf/repo_question.rs` (milestone 16.37): model details
//! for a repo not on the computer (S-9.18).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use gateway_conformance::discovery::{Discovery, settings_path, start_live};
    use gateway_conformance::http::{RawResponse, request};
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome, fake_exe};
    use gateway_fakes::FakeServer;
    use gateway_fakes::hf::{self, HfConfig, ModelDetails};
    use gateway_fakes::record::{self, RequestRecord};
    use gateway_fakes::rule::Rule;
    use serde_json::{Value, json};

    pub(super) const REPO: &str = "Qwen/Qwen3-4B-GGUF";
    pub(super) const OWNER_TOKEN: &str = "hf_owner_secret_token";

    /// A test's home and the fake Hugging Face. Fields are dropped in order:
    /// the fake stops before the home is removed, also when a test fails.
    pub(super) struct Setup {
        pub(super) hf: Option<FakeServer>,
        pub(super) gateway: RunningGateway,
        pub(super) found: Discovery,
        pub(super) home: TestHome,
    }

    pub(super) fn hf_root(home: &TestHome) -> PathBuf {
        home.root().join("hf")
    }

    /// A Gateway whose `[hf]` names the fake Hugging Face and the owner's
    /// token, which serves [`REPO`] and a gated repo, configured by
    /// `config`; started with `extra` environment variables.
    pub(super) fn setup(test: &str, config: &HfConfig, extra: &[(&str, &str)]) -> Setup {
        setup_with(test, config, extra, &format!("token = \"{OWNER_TOKEN}\"\n"))
    }

    /// As [`setup`], with `hf_lines` in place of the owner's token in
    /// `[hf]`.
    pub(super) fn setup_with(
        test: &str,
        config: &HfConfig,
        extra: &[(&str, &str)],
        hf_lines: &str,
    ) -> Setup {
        let home = TestHome::new(test).unwrap();
        let root = hf_root(&home);
        hf::add_file(&root, REPO, "Qwen3-4B-Q4_K_M.gguf", &[1; 400]).unwrap();
        hf::add_file(&root, REPO, "Qwen3-4B-Q8_0.gguf", &[2; 800]).unwrap();
        hf::add_file(&root, REPO, "mmproj-Qwen3-4B-f16.gguf", &[3; 50]).unwrap();
        hf::add_file(&root, REPO, "README.md", b"# Qwen3-4B").unwrap();
        hf::add_file(&root, "acme/Locked-GGUF", "Locked-Q4_K_M.gguf", &[4; 10]).unwrap();
        let mut config = config.clone();
        config
            .gated
            .insert("acme/Locked-GGUF".to_owned(), OWNER_TOKEN.to_owned());
        config.models.insert(
            REPO.to_owned(),
            ModelDetails {
                downloads: 7,
                pipeline_tag: Some("text-generation".to_owned()),
                ..ModelDetails::default()
            },
        );
        hf::write_config(&root, &config).unwrap();
        let hf = FakeServer::start(&fake_exe("fake-hf").unwrap(), &root).unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(
            &settings,
            format!(
                "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"hf-test-key\"\n\n\
                 [hf]\nbase_url = \"{}\"\n{hf_lines}\n\
                 [[profile]]\nname = \"default\"\nmodels = []\n",
                hf.url()
            ),
        )
        .unwrap();
        gateway_conformance::select_profile(&settings, "default").unwrap();
        let mut command = GatewayCommand::new(&home);
        for (name, value) in extra {
            command = command.env(name, value);
        }
        let (gateway, found) = start_live(&home, command).unwrap();
        Setup {
            hf: Some(hf),
            gateway,
            found,
            home,
        }
    }

    pub(super) fn finish(setup: Setup) {
        let Setup {
            hf, gateway, home, ..
        } = setup;
        gateway.kill().unwrap();
        if let Some(hf) = hf {
            hf.stop().unwrap();
        }
        home.remove().unwrap();
    }

    /// The sign-in cookie `/auth` sets, as a `Cookie` header.
    pub(super) fn cookie(found: &Discovery) -> String {
        let path = format!("/auth?key={}", found.api_key);
        let answer = request(found.port, "GET", &path, &[]).unwrap();
        assert_eq!(answer.status, 302);
        let set = answer.header("set-cookie").unwrap();
        format!("Cookie: {}", set.split(';').next().unwrap())
    }

    pub(super) fn get(found: &Discovery, path: &str, headers: &[&str]) -> RawResponse {
        request(found.port, "GET", path, headers).unwrap()
    }

    /// An error answer's status, code and message.
    pub(super) fn refusal(answer: &RawResponse) -> (u16, String, String) {
        let body = answer.json().unwrap();
        assert!(
            body["error"].is_object(),
            "not an error answer: {} {}",
            answer.status,
            answer.text()
        );
        (
            answer.status,
            body["error"]["code"].as_str().unwrap().to_owned(),
            body["error"]["message"].as_str().unwrap().to_owned(),
        )
    }

    /// The requests the fake Hugging Face received whose path starts with
    /// `prefix`.
    pub(super) fn sent(setup: &Setup, prefix: &str) -> Vec<RequestRecord> {
        record::requests(&hf_root(&setup.home))
            .unwrap()
            .into_iter()
            .filter(|sent| sent.path().starts_with(prefix))
            .collect()
    }

    #[test]
    fn c8_5_s17_13_s17_15_search_passes_hugging_face_s_answer_back() {
        let setup = setup("c8_5_s17_13_search_passes_back", &HfConfig::default(), &[]);
        let key = setup.found.bearer();
        let path = "/admin/hf/search?q=qwen3&filter=gguf&sort=downloads&direction=-1&limit=5&full=true&pipeline_tag=text-generation&other=x";
        let answer = get(&setup.found, path, &[&key]);
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(
            answer.header("content-type"),
            Some("application/json; charset=utf-8")
        );
        let results = answer.json().unwrap();
        assert_eq!(results[0]["id"], json!(REPO));
        assert_eq!(results[0]["gated"], json!(false));
        assert_eq!(results[0]["private"], json!(false));
        assert!(results[0]["siblings"].is_array());
        let searches = sent(&setup, "/api/models");
        assert_eq!(searches.len(), 1);
        assert_eq!(
            searches[0].target,
            "/api/models?search=qwen3&filter=gguf&sort=downloads&direction=-1&limit=5&full=true&pipeline_tag=text-generation"
        );
        // The fake's own answer, unchanged.
        let direct = request(
            setup.hf.as_ref().unwrap().port(),
            "GET",
            &searches[0].target,
            &[],
        )
        .unwrap();
        assert_eq!(answer.body, direct.body);
        // With Hugging Face's own `Content-Type` (S-17.13), never sniffed.
        assert_eq!(answer.header("content-type"), direct.header("content-type"));
        assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
        // A gated repo keeps Hugging Face's own `gated`.
        let answer = get(&setup.found, "/admin/hf/search?q=locked", &[&key]);
        assert_eq!(answer.json().unwrap()[0]["gated"], json!("manual"));
        finish(setup);
    }

    #[test]
    fn s17_13_bad_search_fields_are_refused_before_anything_is_sent() {
        let setup = setup("s17_13_bad_search_fields", &HfConfig::default(), &[]);
        let key = setup.found.bearer();
        for (query, message) in [
            ("q=a&q=b", "duplicate query field q"),
            (
                "pipeline_tag=text-generation&pipeline_tag=text-to-image",
                "pipeline_tag must appear at most once",
            ),
            ("sort=likes", "unsupported sort value \"likes\""),
            ("filter=onnx", "unsupported filter value \"onnx\""),
            ("pipeline_tag=chat", "unsupported pipeline_tag \"chat\""),
            ("limit=0", "limit must be an integer from 1 through 100"),
            ("limit=101", "limit must be an integer from 1 through 100"),
        ] {
            let answer = get(&setup.found, &format!("/admin/hf/search?{query}"), &[&key]);
            assert_eq!(
                refusal(&answer),
                (400, "malformed_request".to_owned(), message.to_owned()),
                "{query}"
            );
        }
        assert!(sent(&setup, "/").is_empty());
        finish(setup);
    }

    #[test]
    fn s17_13_c11_2_hugging_face_s_refusals_and_failures() {
        let long = "y".repeat(3000);
        let config = HfConfig {
            rules: vec![
                Rule::new("/api/models", 404, &long).times(1),
                Rule::new("/api/models", 429, "slow down").times(1),
                Rule::new("/api/models", 503, "busy").times(1),
                Rule::new("/api/models", 200, "<html>not json</html>").times(1),
            ],
            ..HfConfig::default()
        };
        let mut setup = setup("s17_13_c11_2_refusals", &config, &[]);
        let key = setup.found.bearer();
        let ask = || refusal(&get(&setup.found, "/admin/hf/search?q=a", &[&key]));
        assert_eq!(
            ask(),
            (
                404,
                "upstream_client_error".to_owned(),
                format!("Hugging Face answered 404: {}", "y".repeat(2000))
            )
        );
        assert_eq!(
            ask(),
            (
                429,
                "upstream_rate_limited".to_owned(),
                "Hugging Face answered 429: slow down".to_owned()
            )
        );
        assert_eq!(
            ask(),
            (
                502,
                "upstream_error".to_owned(),
                "Hugging Face answered 503: busy".to_owned()
            )
        );
        assert_eq!(
            ask(),
            (
                502,
                "upstream_protocol".to_owned(),
                "Hugging Face's answer is not JSON".to_owned()
            )
        );
        // A missing repo's page: Hugging Face's own 401, kept as a 4xx.
        let answer = get(&setup.found, "/admin/hf/model/nobody/nothing", &[&key]);
        assert_eq!(refusal(&answer).0, 401);
        assert_eq!(refusal(&answer).1, "upstream_client_error");
        // Nobody there.
        setup.hf.take().unwrap().stop().unwrap();
        let (status, code, message) = ask();
        assert_eq!((status, code.as_str()), (502, "upstream_transport"));
        assert!(
            message.starts_with("Hugging Face could not be reached: "),
            "{message}"
        );
        assert_eq!(get(&setup.found, "/health", &[]).status, 200);
        finish(setup);
    }

    #[test]
    fn c8_5_s17_14_s17_15_a_model_s_page_with_its_files_sizes() {
        let setup = setup("c8_5_s17_14_model_page", &HfConfig::default(), &[]);
        let key = setup.found.bearer();
        let answer = get(
            &setup.found,
            "/admin/hf/model/Qwen/Qwen3-4B-GGUF?blobs=false&x=1",
            &[&key],
        );
        assert_eq!(answer.status, 200, "{}", answer.text());
        let page: Value = answer.json().unwrap();
        assert_eq!(page["id"], json!(REPO));
        let siblings = page["siblings"].as_array().unwrap();
        assert_eq!(siblings[0]["rfilename"], json!("Qwen3-4B-Q4_K_M.gguf"));
        assert_eq!(siblings[0]["size"], json!(400));
        let pages = sent(&setup, "/api/models/");
        assert_eq!(pages[0].target, "/api/models/Qwen/Qwen3-4B-GGUF?blobs=true");
        let answer = get(&setup.found, "/admin/hf/model/acme/Locked-GGUF", &[&key]);
        assert_eq!(answer.json().unwrap()["gated"], json!("manual"));
        finish(setup);
    }

    #[test]
    fn s17_14_s17_17_bad_owners_and_names_are_refused_before_anything_is_sent() {
        let setup = setup("s17_14_s17_17_bad_names", &HfConfig::default(), &[]);
        let key = setup.found.bearer();
        for (owner, name) in [
            ("Qwen%2FQwen3-4B-GGUF", "x"),
            ("Qwen", "..%2F..%2Fx"),
            ("..", "x"),
            ("...", "x"),
            ("Qwen", "a%5Cb"),
            ("Qwen", "a%20b"),
        ] {
            let answer = get(
                &setup.found,
                &format!("/admin/hf/model/{owner}/{name}"),
                &[&key],
            );
            assert_eq!(
                refusal(&answer),
                (
                    400,
                    "malformed_request".to_owned(),
                    format!(
                        "repo `{owner}/{name}` is not an owner/name pair of path-safe segments"
                    )
                ),
                "{owner}/{name}"
            );
            let answer = get(
                &setup.found,
                &format!("/admin/hf/model/{owner}/{name}/versions"),
                &[&key],
            );
            assert_eq!(
                refusal(&answer),
                (
                    400,
                    "malformed_request".to_owned(),
                    format!("Invalid repo: '{owner}/{name}'")
                ),
                "{owner}/{name}"
            );
        }
        for (owner, name) in [("a--b", "x"), ("a", "x.git"), ("-a", "x")] {
            let answer = get(
                &setup.found,
                &format!("/admin/hf/model/{owner}/{name}/versions"),
                &[&key],
            );
            assert_eq!(refusal(&answer).0, 400, "{owner}/{name}");
        }
        assert!(sent(&setup, "/").is_empty());
        finish(setup);
    }
}

#[cfg(test)]
#[path = "hf/versions.rs"]
mod versions;

#[cfg(test)]
#[path = "hf/tokens.rs"]
mod tokens;

#[cfg(test)]
#[path = "hf/readme.rs"]
mod readme;

#[cfg(test)]
#[path = "hf/token_route.rs"]
mod token_route;

#[cfg(test)]
#[path = "hf/token_check.rs"]
mod token_check;

#[cfg(test)]
#[path = "hf/relay.rs"]
mod relay;

#[cfg(test)]
#[path = "hf/repo_question.rs"]
mod repo_question;
