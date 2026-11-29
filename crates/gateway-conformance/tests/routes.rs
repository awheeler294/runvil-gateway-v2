//! The HTTP side as Workshop's raw probes and other callers see it: `/health`,
//! framing, the `Host` check, the key, the error envelope and unknown routes
//! (C-1.4, C-1.5, C-2.1, C-2.2, C-10.1, C-10.3, C-11.1, S-3.1, S-3.5, S-4.16,
//! S-4.17).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use gateway_conformance::discovery::{Discovery, start_live};
    use gateway_conformance::http::{RawConnection, RawResponse, exchange, request};
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};
    use serde_json::json;

    fn start(test: &str) -> (TestHome, RunningGateway, Discovery) {
        let home = TestHome::new(test).unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        (home, gateway, found)
    }

    fn finish(home: TestHome, gateway: RunningGateway) {
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    /// Checks `answer` is the error envelope with this status, type, code and
    /// message (C-11.1).
    fn assert_envelope(answer: &RawResponse, status: u16, kind: &str, code: &str, message: &str) {
        assert_eq!(answer.status, status, "{}", answer.text());
        assert_eq!(
            answer.json().unwrap(),
            json!({"error": {"message": message, "type": kind, "code": code}})
        );
        assert_eq!(answer.header("content-type"), Some("application/json"));
    }

    #[test]
    fn c2_1_health_answers_ok_without_a_key() {
        let (home, gateway, found) = start("c2_1_health_answers_ok_without_a_key");
        for headers in [
            &[][..],
            &["Authorization: Bearer wrong"][..],
            &[found.bearer().as_str()][..],
        ] {
            let answer = request(found.port, "GET", "/health", headers).unwrap();
            assert_eq!(answer.status, 200, "{headers:?}");
            assert_eq!(answer.header("content-type"), Some("application/json"));
            assert_eq!(
                answer.header("content-length"),
                Some(answer.body.len().to_string().as_str())
            );
            // Callers ignore the body (C-2.1); it says `ok` (S-4.15).
            assert_eq!(answer.json().unwrap()["status"], "ok", "{headers:?}");
        }
        finish(home, gateway);
    }

    #[test]
    fn s4_14_s4_15_health_gives_the_version_only_to_a_caller_let_in() {
        let (home, gateway, found) =
            start("s4_14_s4_15_health_gives_the_version_only_to_a_caller_let_in");
        let bearer = found.bearer();
        for (headers, shown) in [
            // A program here without a key is let in (S-3.2).
            (&[][..], true),
            (&[bearer.as_str()][..], true),
            (&["x-api-key: wrong"][..], false),
            (&["Authorization: Bearer wrong"][..], false),
            (&["Sec-Fetch-Site: cross-site"][..], false),
        ] {
            let answer = request(found.port, "GET", "/health", headers).unwrap();
            assert_eq!(answer.status, 200, "{headers:?}");
            let body = answer.json().unwrap();
            assert_eq!(body["status"], "ok");
            assert!(body["models"].is_array(), "{body}");
            assert!(body.get("hf_relay").is_some(), "{body}");
            if shown {
                assert_eq!(body["version"], json!(found.version), "{headers:?}");
            } else {
                assert!(body.get("version").is_none(), "{headers:?}");
            }
        }
        // Wrong keys on `/health` lock nothing: the right key still works.
        let answer = request(found.port, "GET", "/v1/models", &[&bearer]).unwrap();
        assert_eq!(answer.status, 200);
        finish(home, gateway);
    }

    #[test]
    fn c2_2_s4_15_the_full_health_body_keeps_the_probe_s_framing() {
        let (home, gateway, found) =
            start("c2_2_s4_15_the_full_health_body_keeps_the_probe_s_framing");
        let mut connection = RawConnection::open(found.port).unwrap();
        connection
            .send(&format!(
                "GET /health HTTP/1.0
Host: 127.0.0.1:{}

",
                found.port
            ))
            .unwrap();
        let answer = connection.read_response_within(64 * 1024).unwrap();
        assert_eq!(answer.status, 200);
        assert_eq!(answer.header("transfer-encoding"), None);
        assert_eq!(
            answer.header("content-length"),
            Some(answer.body.len().to_string().as_str())
        );
        assert!(answer.body.len() <= 64 * 1024);
        let head: usize = answer
            .headers
            .iter()
            .map(|(name, value)| name.len() + value.len() + 4)
            .sum();
        assert!(head <= 16 * 1024);
        let body = answer.json().unwrap();
        assert_eq!(body["status"], "ok");
        assert_eq!(body["version"], json!(found.version));
        finish(home, gateway);
    }

    #[test]
    fn c2_2_health_answers_an_http_1_0_probe() {
        let (home, gateway, found) = start("c2_2_health_answers_an_http_1_0_probe");
        let mut connection = RawConnection::open(found.port).unwrap();
        connection
            .send(&format!(
                "GET /health HTTP/1.0\r\nHost: 127.0.0.1:{}\r\n\r\n",
                found.port
            ))
            .unwrap();
        let answer = connection.read_response().unwrap();
        assert_eq!(answer.status, 200);
        assert!(
            answer.status_line.starts_with("HTTP/1."),
            "{}",
            answer.status_line
        );
        assert!(
            connection.is_closed().unwrap(),
            "the HTTP/1.0 connection stayed open"
        );
        finish(home, gateway);
    }

    #[test]
    fn c1_4_c2_2_c10_3_validation_pair_on_one_connection() {
        let (home, gateway, found) = start("c1_4_c2_2_c10_3_validation_pair_on_one_connection");
        let port = found.port;
        for (bearer, expected) in [(found.api_key.as_str(), 200), ("stale-key", 401)] {
            let mut connection = RawConnection::open(port).unwrap();
            connection
                .send(&format!(
                    "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: keep-alive\r\n\r\n"
                ))
                .unwrap();
            let health = connection.read_response().unwrap();
            assert_eq!(health.status, 200);
            connection
                .send(&format!(
                    "GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAuthorization: Bearer {bearer}\r\n\r\n"
                ))
                .unwrap();
            let models = connection.read_response().unwrap();
            assert_eq!(models.status, expected, "{}", models.text());
            assert!(connection.is_closed().unwrap());
        }
        finish(home, gateway);
    }

    #[test]
    fn c1_5_s3_5_only_this_computers_names_are_admitted() {
        let (home, gateway, found) = start("c1_5_s3_5_only_this_computers_names_are_admitted");
        let port = found.port;
        let get = |path: &str, host: Option<String>| {
            let host = host.map_or_else(String::new, |host| format!("Host: {host}\r\n"));
            exchange(port, &format!("GET {path} HTTP/1.0\r\n{host}\r\n")).unwrap()
        };
        for host in [
            format!("127.0.0.1:{port}"),
            format!("localhost:{port}"),
            format!("LOCALHOST:{port}"),
            format!("[::1]:{port}"),
        ] {
            assert_eq!(get("/health", Some(host.clone())).status, 200, "{host}");
        }
        for host in [
            Some(format!("evil.example:{port}")),
            Some(format!("127.0.0.1:{}", port.wrapping_add(1))),
            Some("127.0.0.1".to_owned()),
            Some(format!("localhost.evil.example:{port}")),
            None,
        ] {
            for path in ["/health", "/v1/models", "/nope"] {
                let answer = get(path, host.clone());
                assert_eq!(answer.status, 403, "{path} {host:?}");
                assert!(answer.body.is_empty(), "{path} {host:?}: {}", answer.text());
                assert_eq!(answer.header("content-length"), Some("0"));
            }
        }
        // An absolute request target naming another computer is refused too.
        let answer = exchange(
            port,
            &format!("GET http://evil.example:{port}/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
        )
        .unwrap();
        assert_eq!(answer.status, 403);
        finish(home, gateway);
    }

    #[test]
    fn c10_1_c11_1_s3_1_a_missing_key_is_refused_with_the_envelope() {
        let (home, gateway, found) =
            start("c10_1_c11_1_s3_1_a_missing_key_is_refused_with_the_envelope");
        // From this computer the model list needs no key (S-3.2), so a
        // route that does; S-3.1's own message, with loopback trust off, is
        // in `access.rs`.
        let answer = request(found.port, "GET", "/admin/status", &[]).unwrap();
        assert_envelope(
            &answer,
            401,
            "authentication_error",
            "unauthorized",
            "This route needs the Gateway's API key: send Authorization: Bearer <key>, or open the Settings page from the tray.",
        );
        assert_eq!(answer.header("www-authenticate"), Some("Bearer"));
        finish(home, gateway);
    }

    #[test]
    fn c10_3_s3_1_a_wrong_key_is_refused_even_from_this_computer() {
        let (home, gateway, found) =
            start("c10_3_s3_1_a_wrong_key_is_refused_even_from_this_computer");
        let wrong_bearer = format!("Authorization: Bearer {}x", found.api_key);
        let wrong_x_api_key = format!("x-api-key: {}x", found.api_key);
        for header in [
            "Authorization: Bearer wrong",
            "Authorization: Basic dXNlcjpwYXNz",
            wrong_bearer.as_str(),
            wrong_x_api_key.as_str(),
        ] {
            let answer = request(found.port, "GET", "/v1/models", &[header]).unwrap();
            assert_envelope(
                &answer,
                401,
                "authentication_error",
                "unauthorized",
                "Incorrect API key provided.",
            );
            assert_eq!(answer.header("www-authenticate"), Some("Bearer"));
        }
        finish(home, gateway);
    }

    #[test]
    fn s3_1_the_key_is_read_from_bearer_in_any_case_or_x_api_key() {
        let (home, gateway, found) =
            start("s3_1_the_key_is_read_from_bearer_in_any_case_or_x_api_key");
        let key = &found.api_key;
        for header in [
            format!("Authorization: Bearer {key}"),
            format!("Authorization: bearer {key}"),
            format!("Authorization: BEARER    {key}   "),
            format!("x-api-key: {key}"),
        ] {
            let answer = request(found.port, "GET", "/v1/models", &[&header]).unwrap();
            assert_eq!(answer.status, 200, "{header}: {}", answer.text());
        }
        let other_scheme = request(
            found.port,
            "GET",
            "/v1/models",
            &["Authorization: Basic abc", &format!("x-api-key: {key}")],
        )
        .unwrap();
        assert_eq!(other_scheme.status, 200, "{}", other_scheme.text());
        finish(home, gateway);
    }

    #[test]
    fn s4_17_unknown_paths_and_wrong_methods_need_no_key() {
        let (home, gateway, found) = start("s4_17_unknown_paths_and_wrong_methods_need_no_key");
        for headers in [&[][..], &["Authorization: Bearer wrong"][..]] {
            for path in ["/nope", "/admin/nope", "/v1/nope/extra"] {
                let answer = request(found.port, "GET", path, headers).unwrap();
                assert_envelope(
                    &answer,
                    404,
                    "invalid_request_error",
                    "route_not_found",
                    "API endpoint not found",
                );
            }
            let answer = request(found.port, "POST", "/v1/models", headers).unwrap();
            assert_envelope(
                &answer,
                405,
                "invalid_request_error",
                "method_not_allowed",
                "Method POST is not allowed on /v1/models",
            );
            assert_eq!(answer.header("allow"), Some("GET"));
        }
        finish(home, gateway);
    }

    #[test]
    fn s4_16_llama_server_routes_are_not_found_whatever_the_method() {
        let (home, gateway, found) =
            start("s4_16_llama_server_routes_are_not_found_whatever_the_method");
        for (method, path) in [
            ("POST", "/health"),
            ("POST", "/completion"),
            ("GET", "/tokenize"),
            ("POST", "/props"),
            ("POST", "/slots/0?action=save"),
        ] {
            let answer = request(found.port, method, path, &[]).unwrap();
            assert_envelope(
                &answer,
                404,
                "invalid_request_error",
                "route_not_found",
                "API endpoint not found",
            );
        }
        finish(home, gateway);
    }
}
