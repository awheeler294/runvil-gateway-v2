//! The Runvil cloud model sheet, from outside (milestone 15.3, feature
//! 29a): read from its copy on disk and downloaded in the background once
//! the Gateway serves (S-16.29, C-14.1), answered by `GET
//! /admin/cloud-models` (S-16.30) and downloaded again by `POST
//! /admin/cloud-models/refresh` (S-16.31), from a stand-in named by
//! `RUNVIL_MODELS_SHEET_URL` (`[server] cloud_models_url`: `config/sheet_address.rs`).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use gateway_conformance::discovery::{Discovery, settings_path, start_live};
    use gateway_conformance::http::{RawResponse, request};
    use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
    use gateway_fakes::FakeServer;
    use gateway_fakes::provider::{self, ProviderConfig};
    use gateway_fakes::record;
    use gateway_fakes::rule::Rule;
    use serde_json::{Value, json};

    /// A sheet of schema version `version`, generated at `at`, with one
    /// provider and one model.
    fn sheet(version: u32, at: &str, model: &str) -> String {
        json!({
            "schema_version": version,
            "generated_at": at,
            "providers": {"openai": {
                "display_name": "OpenAI", "tier": "prime", "status": "ok",
                "fetched_at": at, "openai_base_url": "https://api.openai.com/v1",
                "env_vars": [{"name": "OPENAI_API_KEY", "role": "key", "default": null}],
                "models": [{
                    "id": model, "display_name": model, "family": "gpt",
                    "variant_of": null, "variant": null, "kind": "chat",
                    "context_window": 128_000, "max_output": 16_384, "languages": [],
                    "images": true, "pdf_input": false, "video_input": false,
                    "audio_input": false, "batch": false, "citations": false,
                    "code_execution": false, "structured_outputs": true,
                    "tool_calling": true,
                    "thinking": {"supported": false, "enabled": false, "adaptive": false},
                    "effort_levels": [], "default_effort": null, "pricing": null,
                    "deprecation": null, "released_at": null
                }]
            }}
        })
        .to_string()
    }

    const NEW: &str = "2999-01-01T00:00:00Z";
    const OLD: &str = "2000-01-01T00:00:00Z";

    struct Setup {
        stand: Option<FakeServer>,
        gateway: RunningGateway,
        found: Discovery,
        home: TestHome,
    }

    impl Setup {
        /// A Gateway whose sheet comes from the stand-in answering `rules`,
        /// with `copy` as its copy on disk when given.
        fn new(test: &str, rules: Vec<Rule>, copy: Option<&str>) -> Self {
            let home = TestHome::new(test).unwrap();
            let root = home.root().join("stand");
            fs::create_dir_all(&root).unwrap();
            let config = ProviderConfig {
                rules,
                ..ProviderConfig::default()
            };
            provider::write_config(&root, &config).unwrap();
            let stand = FakeServer::start(&fake_exe("fake-provider").unwrap(), &root).unwrap();
            let settings = settings_path(&home);
            fs::create_dir_all(settings.parent().unwrap()).unwrap();
            fs::write(
                &settings,
                format!(
                    "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"k\"\n\n\
                     [hf]\nbase_url = \"{NO_HF}\"\n\n[[profile]]\nname = \"default\"\nmodels = []\n"
                ),
            )
            .unwrap();
            gateway_conformance::select_profile(&settings, "default").unwrap();
            if let Some(copy) = copy {
                fs::write(copy_path(&home), copy).unwrap();
            }
            let command = GatewayCommand::new(&home).env(
                "RUNVIL_MODELS_SHEET_URL",
                format!("{}/sheet.json", stand.url()),
            );
            let (gateway, found) = start_live(&home, command).unwrap();
            Self {
                stand: Some(stand),
                gateway,
                found,
                home,
            }
        }

        fn address(&self) -> String {
            format!("{}/sheet.json", self.stand.as_ref().unwrap().url())
        }

        fn answer(&self, rules: Vec<Rule>) {
            let config = ProviderConfig {
                rules,
                ..ProviderConfig::default()
            };
            provider::write_config(&self.home.root().join("stand"), &config).unwrap();
        }

        fn downloads(&self) -> usize {
            record::requests(&self.home.root().join("stand"))
                .unwrap()
                .len()
        }

        fn get(&self) -> RawResponse {
            let key = self.found.bearer();
            request(self.found.port, "GET", "/admin/cloud-models", &[&key]).unwrap()
        }

        fn refresh(&self) -> RawResponse {
            let key = self.found.bearer();
            request(
                self.found.port,
                "POST",
                "/admin/cloud-models/refresh",
                &[&key],
            )
            .unwrap()
        }

        /// `GET /admin/cloud-models` once it answers other than 503.
        fn settled(&self) -> RawResponse {
            let until = Instant::now() + Duration::from_secs(20);
            loop {
                let answer = self.get();
                if answer.status != 503 || Instant::now() > until {
                    return answer;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }

        fn finish(self) {
            let Self {
                stand,
                gateway,
                home,
                ..
            } = self;
            gateway.kill().unwrap();
            if let Some(stand) = stand {
                stand.stop().unwrap();
            }
            home.remove().unwrap();
        }
    }

    fn copy_path(home: &TestHome) -> PathBuf {
        home.home()
            .join(".runvil")
            .join("cloud-provider-models.json")
    }

    fn served(body: &str) -> Rule {
        Rule::new("/sheet.json", 200, body).header("content-type", "application/json")
    }

    fn refusal(answer: &RawResponse) -> (u16, String, String) {
        let body: Value = answer.json().unwrap();
        let text = |key: &str| body["error"][key].as_str().unwrap_or_default().to_owned();
        (answer.status, text("code"), text("message"))
    }

    #[test]
    fn c14_1_s16_29_s16_30_the_sheet_is_downloaded_kept_and_answered() {
        let body = sheet(1, NEW, "gpt-new");
        let setup = Setup::new("c14_1_sheet_downloaded", vec![served(&body)], None);
        let answer = setup.settled();
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.text(), body, "as published");
        assert_eq!(fs::read_to_string(copy_path(&setup.home)).unwrap(), body);
        let sent = record::requests(&setup.home.root().join("stand")).unwrap();
        assert_eq!(sent.len(), 1);
        // Anonymous: no key and no identifying header.
        for header in ["authorization", "user-agent", "cookie"] {
            assert!(sent[0].header(header).is_none(), "{header}");
        }
        // This computer only, with the key or the sign-in cookie.
        let keyless = request(setup.found.port, "GET", "/admin/cloud-models", &[]).unwrap();
        assert_eq!(keyless.status, 401);
        setup.finish();
    }

    #[test]
    fn s16_29_a_fresh_copy_is_used_at_once_without_a_download() {
        let copy = sheet(1, NEW, "gpt-copy");
        let setup = Setup::new(
            "s16_29_fresh_copy",
            vec![served(&sheet(1, NEW, "x"))],
            Some(&copy),
        );
        let answer = setup.get();
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.text(), copy);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(setup.downloads(), 0);
        setup.finish();
    }

    #[test]
    fn s16_29_an_old_or_unreadable_copy_is_replaced_by_a_download() {
        let fresh = sheet(1, NEW, "gpt-fresh");
        for (test, copy) in [
            ("s16_29_old_copy", sheet(1, OLD, "gpt-old")),
            ("s16_29_other_version_copy", sheet(2, NEW, "gpt-v2")),
            ("s16_29_broken_copy", "{not json".to_owned()),
        ] {
            let setup = Setup::new(test, vec![served(&fresh)], Some(&copy));
            let until = Instant::now() + Duration::from_secs(20);
            while setup.get().text() != fresh && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(100));
            }
            assert_eq!(setup.get().text(), fresh, "{test}");
            assert_eq!(fs::read_to_string(copy_path(&setup.home)).unwrap(), fresh);
            setup.finish();
        }
    }

    #[test]
    fn s16_30_s16_31_c11_2_failed_downloads_and_refreshes() {
        let setup = Setup::new(
            "s16_30_failed_downloads",
            vec![Rule::new("/sheet.json", 500, "down")],
            None,
        );
        let (status, code, message) = refusal(&setup.settled());
        assert_eq!((status, code.as_str()), (502, "cloud_models_unavailable"));
        let prefix = format!(
            "cloud model sheet download from {} failed: ",
            setup.address()
        );
        assert!(message.starts_with(&prefix), "{message}");
        // A refresh downloads whatever the copy's age and answers the sheet.
        let first = sheet(1, NEW, "gpt-1");
        setup.answer(vec![served(&first)]);
        let answer = setup.refresh();
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.text(), first);
        // Refusals keep the sheet in use.
        let too_big = "x".repeat(4 * 1024 * 1024 + 1);
        let cases = [
            (
                served(&too_big),
                "cloud_models_body_too_large",
                "the cloud model sheet announced 4194305 bytes, more than the 4194304 allowed",
            ),
            (
                served(&sheet(2, NEW, "gpt-2")),
                "cloud_models_schema_version",
                "the cloud model sheet has schema version 2; this Gateway reads version 1",
            ),
        ];
        for (rule, code, message) in cases {
            setup.answer(vec![rule]);
            let (status, got_code, got_message) = refusal(&setup.refresh());
            assert_eq!(
                (status, got_code.as_str(), got_message.as_str()),
                (502, code, message)
            );
            assert_eq!(setup.get().text(), first);
        }
        setup.answer(vec![served("{\"schema_version\": 1}")]);
        let (status, code, _) = refusal(&setup.refresh());
        assert_eq!((status, code.as_str()), (502, "cloud_models_unavailable"));
        assert_eq!(fs::read_to_string(copy_path(&setup.home)).unwrap(), first);
        setup.finish();
    }

    #[test]
    fn s16_29_s16_31_a_body_over_4_mib_without_a_length_is_refused() {
        let first = sheet(1, NEW, "gpt-1");
        let setup = Setup::new("s16_29_unsized_body", vec![served(&first)], None);
        assert_eq!(setup.settled().status, 200);
        // A body sent in pieces with no Content-Length: refused once read
        // past the limit, and the sheet in use stays.
        let big = format!("{}{}", " ".repeat(4 * 1024 * 1024), first);
        let config = ProviderConfig {
            rules: vec![served(&big)],
            rules_unsized: true,
            ..ProviderConfig::default()
        };
        provider::write_config(&setup.home.root().join("stand"), &config).unwrap();
        let (status, code, message) = refusal(&setup.refresh());
        assert_eq!((status, code.as_str()), (502, "cloud_models_unavailable"));
        assert!(message.contains("over 4194304 bytes"), "{message}");
        assert_eq!(setup.get().text(), first);
        assert_eq!(fs::read_to_string(copy_path(&setup.home)).unwrap(), first);
        setup.finish();
    }

    #[test]
    fn s16_29_s16_31_two_refreshes_at_once_share_one_download() {
        let first = sheet(1, NEW, "gpt-1");
        let setup = Setup::new("s16_31_shared_refresh", vec![served(&first)], None);
        assert_eq!(setup.settled().status, 200);
        let before = setup.downloads();
        let second = sheet(1, NEW, "gpt-2");
        let config = ProviderConfig {
            rules: vec![served(&second)],
            delay_ms: 1500,
            ..ProviderConfig::default()
        };
        provider::write_config(&setup.home.root().join("stand"), &config).unwrap();
        let (port, key) = (setup.found.port, setup.found.bearer());
        let refresh = || {
            let key = key.clone();
            move || request(port, "POST", "/admin/cloud-models/refresh", &[&key]).unwrap()
        };
        let answers = std::thread::scope(|scope| {
            let waiting: Vec<_> = (0..2).map(|_| scope.spawn(refresh())).collect();
            waiting
                .into_iter()
                .map(|thread| thread.join().unwrap())
                .collect::<Vec<_>>()
        });
        for answer in &answers {
            assert_eq!(answer.status, 200, "{}", answer.text());
            assert_eq!(answer.text(), second);
        }
        assert_eq!(setup.downloads(), before + 1, "one download for both");
        setup.finish();
    }

    #[test]
    fn s16_29_e1_23_d439_redirects_stay_https_and_pass_the_address_checks() {
        let first = sheet(1, NEW, "gpt-1");
        let setup = Setup::new("s16_29_redirects", vec![served(&first)], None);
        assert_eq!(setup.settled().status, 200);
        let moved = |to: &str| Rule::new("/sheet.json", 302, "").header("location", to);
        for to in [
            "http://objects.example.com/sheet.json",
            "https://169.254.169.254/latest/meta-data",
            "https://192.168.1.10/sheet.json",
            "https://localhost/sheet.json",
        ] {
            setup.answer(vec![moved(to)]);
            let (status, code, message) = refusal(&setup.refresh());
            assert_eq!(
                (status, code.as_str()),
                (502, "cloud_models_unavailable"),
                "{to}"
            );
            assert!(message.contains("redirect"), "{to}: {message}");
            assert_eq!(setup.get().text(), first, "{to}");
        }
        // A redirect on the sheet's own server is followed.
        let second = sheet(1, NEW, "gpt-2");
        let moved_here = format!("{}/moved.json", setup.stand.as_ref().unwrap().url());
        setup.answer(vec![
            moved(&moved_here),
            Rule::new("/moved.json", 200, &second).header("content-type", "application/json"),
        ]);
        let answer = setup.refresh();
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.text(), second);
        setup.finish();
    }
}
