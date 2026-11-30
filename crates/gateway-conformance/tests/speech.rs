//! Live transcription from outside (feature 32): the live connection's
//! refusals before any speech is loaded (S-23.1: the query, the 503; the
//! key, S-3.2; another website, S-3.18), `speech` and the `endpoints` list
//! in `/admin/status` (S-23.6, S-10.24), and no speech model in the model
//! list before speech is ready (S-9.3, S-23.5). The speech load itself is in
//! [`load`] and [`failures`], with the stand-in kit of [`kit`]; the
//! real-speech check, on the real runtime and models, in [`real`].

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;

    use gateway_conformance::discovery::{Discovery, settings_path, start_live};
    use gateway_conformance::http::{RawResponse, request};
    use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, select_profile};
    use serde_json::{Value, json};

    /// The Gateway's key.
    const KEY: &str = "speech-outside-gateway-key-0123456789";

    /// The route with the one query it takes.
    const ROUTE: &str = "/v1/realtime?intent=transcription";

    /// Two speech models and a profile `speech` naming them; profile
    /// `quiet` names none.
    const SPEECH: &str = "\n[[stt_model]]\nname = \"fast-ears\"\nrole = \"interim\"\n\
        source = \"https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin\"\n\
        sha256 = \"a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002\"\n\
        \n[[stt_model]]\nname = \"slow-ears\"\nrole = \"final\"\n\
        source = \"https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en.bin\"\n\
        sha256 = \"c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d\"\n\
        \n[[profile]]\nname = \"speech\"\nmodels = [\"fast-ears\", \"slow-ears\"]\n\
        \n[[profile]]\nname = \"quiet\"\nmodels = []\n";

    /// A Gateway with [`SPEECH`]'s settings, started with the profile
    /// `profile`.
    fn start(test: &str, profile: &str) -> (TestHome, RunningGateway, Discovery) {
        let home = TestHome::new(test).unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(
            &settings,
            format!(
                "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"{KEY}\"\n\n\
                 [hf]\nbase_url = \"{NO_HF}\"\n{SPEECH}"
            ),
        )
        .unwrap();
        select_profile(&settings, profile).unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        (home, gateway, found)
    }

    fn finish(home: TestHome, gateway: RunningGateway) {
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    /// `GET target` with `headers`.
    fn get(found: &Discovery, target: &str, headers: &[&str]) -> RawResponse {
        request(found.port, "GET", target, headers).unwrap()
    }

    /// `GET path`'s JSON, with the key.
    fn read(found: &Discovery, path: &str) -> Value {
        let answer = get(found, path, &[&found.bearer()]);
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
        answer.json().unwrap()
    }

    /// The `endpoints` list with each row's `ready` and `provisioning`.
    fn endpoints(rows: [(bool, bool); 4]) -> Value {
        let named = [
            ("/v1/chat/completions", "Chat completions"),
            ("/v1/embeddings", "Embeddings"),
            ("/v1/rerank", "Rerank"),
            ("/v1/realtime", "Live transcription"),
        ];
        named
            .iter()
            .zip(rows)
            .map(|((path, name), (ready, provisioning))| {
                json!({"path": path, "name": name, "ready": ready, "provisioning": provisioning})
            })
            .collect()
    }

    #[test]
    fn s23_1_the_query_must_be_exactly_intent_transcription_else_a_bare_400() {
        let (home, gateway, found) = start("s23_1_the_query_must_be_exactly", "quiet");
        let bearer = found.bearer();
        for target in [
            "/v1/realtime",
            "/v1/realtime?intent=transcription&intent=transcription",
            "/v1/realtime?intent=transcription&extra=1",
            "/v1/realtime?intent=realtime",
            "/v1/realtime?intent=transcription=extra",
            "/v1/realtime?intent=",
        ] {
            let answer = get(&found, target, &[&bearer]);
            assert_eq!(answer.status, 400, "{target}: {}", answer.text());
            assert!(answer.body.is_empty(), "{target}: {}", answer.text());
        }
        finish(home, gateway);
    }

    #[test]
    fn s23_1_a_bare_503_without_speech_models_and_before_ready() {
        for (test, profile) in [
            ("s23_1_503_without_speech_models", "quiet"),
            ("s23_1_503_before_ready", "speech"),
        ] {
            let (home, gateway, found) = start(test, profile);
            let answer = get(&found, ROUTE, &[&found.bearer()]);
            assert_eq!(answer.status, 503, "{profile}: {}", answer.text());
            assert!(answer.body.is_empty(), "{profile}: {}", answer.text());
            finish(home, gateway);
        }
    }

    #[test]
    fn s3_2_s3_18_the_key_is_needed_and_another_website_is_refused() {
        let (home, gateway, found) = start("s3_2_s3_18_live_connection_refusals", "speech");
        // A program on this computer without the key (S-3.2).
        for headers in [&[][..], &["Sec-Fetch-Site: none"][..]] {
            let answer = get(&found, ROUTE, headers);
            assert_eq!(answer.status, 401, "{headers:?}: {}", answer.text());
        }
        // Another website, with or without the key (S-3.18).
        let bearer = found.bearer();
        for credential in [vec![], vec![bearer.as_str()]] {
            for origin in ["Origin: http://evil.example", "Origin: null"] {
                let mut headers = credential.clone();
                headers.push(origin);
                let answer = get(&found, ROUTE, &headers);
                assert_eq!(answer.status, 403, "{headers:?}");
                let body = answer.json().unwrap();
                assert_eq!(body["error"]["code"], "origin_not_allowed", "{body}");
            }
        }
        // The Gateway's own address, with the key: past the check.
        let own = format!("Origin: http://127.0.0.1:{}", found.port);
        assert_eq!(get(&found, ROUTE, &[&bearer, &own]).status, 503);
        finish(home, gateway);
    }

    #[test]
    fn s23_6_s10_24_status_holds_speech_and_the_endpoints_list() {
        for (test, profile, configured) in [
            ("s23_6_status_without_speech", "quiet", false),
            ("s23_6_status_with_speech", "speech", true),
        ] {
            let (home, gateway, found) = start(test, profile);
            // With speech models, the speech load fails at once here: no
            // link stand-in (S-23.5).
            let mut status = read(&found, "/admin/status");
            while status["endpoints"][3]["provisioning"] == true {
                std::thread::sleep(std::time::Duration::from_millis(25));
                status = read(&found, "/admin/status");
            }
            assert_eq!(
                status["speech"],
                json!({"configured": configured, "ready": false, "gpu": false}),
                "{profile}"
            );
            assert_eq!(status["endpoints"], endpoints([(false, false); 4]));
            finish(home, gateway);
        }
    }

    #[test]
    fn s9_3_no_speech_model_is_listed_before_speech_is_ready() {
        let (home, gateway, found) = start("s9_3_no_speech_model_listed", "speech");
        let list = read(&found, "/v1/models");
        assert_eq!(list, json!({"object": "list", "data": []}));
        assert_eq!(read(&found, "/admin/status")["models"], json!([]));
        // Speech models are not local models: no load route knows them.
        assert_eq!(read(&found, "/admin/status")["loading_models"], json!([]));
        finish(home, gateway);
    }
}

#[cfg(test)]
#[path = "speech/kit.rs"]
mod kit;

#[cfg(test)]
#[path = "speech/load.rs"]
mod load;

#[cfg(test)]
#[path = "speech/failures.rs"]
mod failures;

#[cfg(test)]
#[path = "speech/live.rs"]
mod live;

#[cfg(test)]
#[path = "speech/session.rs"]
mod session;

#[cfg(test)]
#[path = "speech/sequences.rs"]
mod sequences;

#[cfg(test)]
#[path = "speech/real.rs"]
mod real;
