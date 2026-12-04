//! Who may connect, from outside (feature 7): what a program on this
//! computer gets without a key (C-10.2, S-3.2, S-3.6), `[server]
//! trust_loopback = false`, a fixed address (C-1.6) and that no route
//! shows a secret without the key (S-3.6; old bug
//! https://github.com/cppalliance/runvil-gateway/issues/26).
//!
//! Nothing here listens on an address another computer could reach: that
//! could make Windows ask about its firewall. Another computer's side is
//! tested inside the code (`http-keyless-tests.rs`,
//! `startup/home_network-tests.rs`).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::fs;
    use std::net::TcpListener;

    use gateway_conformance::discovery::{Discovery, settings_path, start_live};
    use gateway_conformance::http::{
        PAGE_FILE_LIMIT, RawConnection, RawResponse, request, request_within,
    };
    use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, select_profile};
    use serde_json::Value;

    const NEEDS_THE_KEY: &str = "This route needs the Gateway's API key: send Authorization: Bearer <key>, or open the Settings page from the tray.";
    const MISSING: &str = "Missing API key: send Authorization: Bearer <key>.";

    /// The Gateway's key in [`start_with`]'s settings.
    const KEY: &str = "feature-seven-gateway-key-0123456789";
    /// A Hugging Face token saved in the settings (S-2.25).
    const HF_TOKEN: &str = "hf_featureSevenSavedToken0123456789";

    /// Starts a Gateway whose settings have `server` added to `[server]`,
    /// the key [`KEY`] and the Hugging Face token [`HF_TOKEN`].
    fn start_with(test: &str, server: &str) -> (TestHome, RunningGateway, Discovery) {
        let home = TestHome::new(test).unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(
            &settings,
            format!(
                "config-version = 0\n\n[server]\napi_key = \"{KEY}\"\n{server}\n\n\
                 [hf]\nbase_url = \"{NO_HF}\"\ntoken = \"{HF_TOKEN}\"\n\n\
                 [[profile]]\nname = \"default\"\nmodels = []\n"
            ),
        )
        .unwrap();
        select_profile(&settings, "default").unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        (home, gateway, found)
    }

    fn finish(home: TestHome, gateway: RunningGateway) {
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    fn message(answer: &RawResponse) -> String {
        answer.json().unwrap()["error"]["message"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// `method path` with `headers` and, for anything but `GET` and `HEAD`,
    /// the body `{}` as JSON. A `HEAD` answer has no body.
    fn send(found: &Discovery, method: &str, path: &str, headers: &[&str]) -> RawResponse {
        let port = found.port;
        let mut text =
            format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
        for header in headers {
            text.push_str(header);
            text.push_str("\r\n");
        }
        if method == "GET" || method == "HEAD" {
            text.push_str("\r\n");
        } else {
            text.push_str("Content-Type: application/json\r\nContent-Length: 2\r\n\r\n{}");
        }
        let mut connection = RawConnection::open(port).unwrap();
        connection.send(&text).unwrap();
        if method == "HEAD" {
            return connection.read_head().unwrap();
        }
        connection.read_response_within(PAGE_FILE_LIMIT).unwrap()
    }

    #[test]
    fn c10_2_s3_2_s3_6_a_program_here_without_a_key_reaches_only_the_listed_routes() {
        let (home, gateway, found) =
            start_with("c10_2_s3_2_s3_6_a_program_here_reaches_only_the_listed", "");
        let list = request(found.port, "GET", "/v1/models", &[]).unwrap();
        assert_eq!(list.status, 200, "{}", list.text());
        let page = request_within(found.port, "GET", "/config/", &[], PAGE_FILE_LIMIT).unwrap();
        assert_eq!(page.status, 200);
        for (method, path) in [
            ("GET", "/admin/status"),
            ("GET", "/admin/library"),
            ("GET", "/admin/folders"),
            ("GET", "/admin/folders/suggested"),
            ("GET", "/admin/caches"),
            ("GET", "/admin/caches/hf_hub"),
            ("POST", "/admin/caches/clear"),
            ("POST", "/admin/load-model"),
            ("POST", "/admin/queue/cancel"),
            ("POST", "/admin/queue/cancel-pending"),
            ("POST", "/shutdown"),
        ] {
            let answer = send(&found, method, path, &[]);
            assert_eq!(answer.status, 401, "{method} {path}");
            assert_eq!(answer.header("www-authenticate"), Some("Bearer"));
            assert_eq!(message(&answer), NEEDS_THE_KEY, "{method} {path}");
        }
        assert_eq!(
            request(found.port, "GET", "/health", &[]).unwrap().status,
            200
        );
        finish(home, gateway);
    }

    #[test]
    fn c10_2_s3_2_with_trust_loopback_off_only_health_and_the_sign_in_link_need_no_key() {
        let (home, gateway, found) = start_with(
            "c10_2_s3_2_with_trust_loopback_off",
            "trust_loopback = false",
        );
        for (method, path) in [
            ("GET", "/v1/models"),
            ("POST", "/v1/chat/completions"),
            ("GET", "/config/"),
            ("GET", "/admin/status"),
        ] {
            let answer = send(&found, method, path, &[]);
            assert_eq!(answer.status, 401, "{method} {path}");
            assert_eq!(message(&answer), MISSING, "{method} {path}");
        }
        assert_eq!(
            request(found.port, "GET", "/health", &[]).unwrap().status,
            200
        );
        let auth = format!("/auth?key={KEY}");
        assert_eq!(request(found.port, "GET", &auth, &[]).unwrap().status, 302);
        let bearer = format!("Authorization: Bearer {KEY}");
        let keyed = request(found.port, "GET", "/v1/models", &[&bearer]).unwrap();
        assert_eq!(keyed.status, 200);
        finish(home, gateway);
    }

    #[test]
    fn c1_6_a_fixed_address_is_kept_and_serves_with_the_key_given() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let (home, gateway, found) = start_with(
            "c1_6_a_fixed_address_is_kept",
            &format!("bind = \"127.0.0.1:{port}\""),
        );
        assert_eq!(found.port, port);
        // As a caller given the address and the key, not discovery, reads
        // it: the Harness client's model catalog (C-1.6).
        let base = format!("http://127.0.0.1:{port}/v1");
        let catalog = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(harness_gateway_client::fetch_model_catalog(&base, KEY));
        assert!(catalog.is_ok(), "{catalog:?}");
        finish(home, gateway);
    }

    /// `path` from the OpenAPI document with each `{name}` filled in.
    fn filled(path: &str) -> String {
        path.split('/')
            .map(|part| match part {
                "{rest}" => "app.js",
                part if part.starts_with('{') => "x",
                part => part,
            })
            .collect::<Vec<_>>()
            .join("/")
    }

    /// Old bug https://github.com/cppalliance/runvil-gateway/issues/26: any
    /// program on the computer could read the saved provider keys without
    /// the Gateway's key. Every route the Gateway documents is asked
    /// without a key, as a program and as the page would: only S-3.2's
    /// routes answer, and no answer, body or headers, holds the key, a
    /// saved secret or a real path (S-3.9).
    #[test]
    fn s3_6_s3_2_no_route_shows_a_secret_without_the_key() {
        let (home, gateway, found) = start_with("s3_6_s3_2_no_route_shows_a_secret", "");
        let bearer = format!("Authorization: Bearer {KEY}");
        let document = request_within(
            found.port,
            "GET",
            "/openapi.json",
            &[&bearer],
            PAGE_FILE_LIMIT,
        )
        .unwrap();
        let document: Value = document.json().unwrap();
        let keyless = [
            "/v1/models",
            "/v1/models/",
            "/v1/models/{id}",
            "/v1/chat/completions",
            // Old-style completions and Responses (S-3.2; online models
            // still need the key, S-3.7).
            "/v1/completions",
            "/v1/responses",
            // Anthropic Messages and their count (S-3.2; online models
            // still need the key, S-3.7).
            "/v1/messages",
            "/v1/messages/count_tokens",
            // The model server's own routes and the token count (S-3.2).
            "/v1/chat/completions/count_tokens",
            "/tokenize",
            "/detokenize",
            "/props",
            "/props/",
            // llama-server's router list (S-4.13); loading and unloading
            // through it need the key.
            "/models",
            "/models/",
            "/v1/tools/web_search",
            "/health",
            "/config",
            "/config/",
            "/config/{rest}",
            // Admitted like the page (E-2.4, decision 520); its data needs the key.
            "/docs",
            // The identity proof needs no key (S-3.17, decision 619); its
            // answer is a proof, never the key.
            "/admin/identity",
        ];
        // This test's folder, where every real path lies, as it may be
        // written: with `\`, with `/`, and `\` escaped in JSON (S-3.9).
        let root = home.root().display().to_string();
        let paths = [
            root.clone(),
            root.replace('\\', "/"),
            root.replace('\\', "\\\\"),
        ];
        let mut asked = 0;
        for (path, operations) in document["paths"].as_object().unwrap() {
            for method in operations.as_object().unwrap().keys() {
                let method = method.to_ascii_uppercase();
                for headers in [&[][..], &["Sec-Fetch-Site: same-origin"][..]] {
                    let answer = send(&found, &method, &filled(path), headers);
                    // The headers too: a secret or a path could hide there.
                    let mut text = answer.text();
                    for (name, value) in &answer.headers {
                        writeln!(text, "{name}: {value}").unwrap();
                    }
                    assert!(!text.contains(KEY), "{method} {path}: {text}");
                    assert!(!text.contains(HF_TOKEN), "{method} {path}: {text}");
                    for real in &paths {
                        assert!(!text.contains(real.as_str()), "{method} {path}: {text}");
                    }
                    if !keyless.contains(&path.as_str()) {
                        assert_eq!(answer.status, 401, "{method} {path}");
                    }
                    asked += 1;
                }
            }
        }
        assert!(asked > 40, "{asked}");
        // The Gateway is still serving: `/shutdown` was refused too.
        assert_eq!(
            request(found.port, "GET", "/health", &[]).unwrap().status,
            200
        );
        finish(home, gateway);
    }
}
