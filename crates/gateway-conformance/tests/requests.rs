//! The request monitor from outside (milestone 17.5, feature 28): a chat's
//! reply names its row (S-21.24), the row is recorded with its error when
//! the route refuses it (S-21.14, S-21.15; old-style completions and
//! Responses too, milestone 19.12), and the three monitor routes
//! answer the Settings page's sign-in cookie only, never the key alone, not
//! without a credential and not from another website (S-21.2, S-21.21 to
//! S-21.23, S-3.18). The Gateway's key typed in a prompt is shown
//! `<redacted>` (decision 579).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use gateway_conformance::discovery::{Discovery, start_live};
    use gateway_conformance::http::{RawResponse, post, request};
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};
    use serde_json::{Value, json};

    fn start(test: &str) -> (TestHome, RunningGateway, Discovery) {
        let home = TestHome::new(test).unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        (home, gateway, found)
    }

    fn finish(home: TestHome, gateway: RunningGateway) {
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    /// The sign-in cookie `/auth` sets, as a `Cookie:` header.
    fn cookie(found: &Discovery) -> String {
        let path = format!("/auth?key={}", found.api_key);
        let answer = request(found.port, "GET", &path, &[]).unwrap();
        assert_eq!(answer.status, 302);
        let set = answer.header("set-cookie").unwrap();
        format!("Cookie: {}", set.split(';').next().unwrap())
    }

    /// `method path` as the Settings page sends it.
    fn as_page(found: &Discovery, cookie: &str, method: &str, path: &str) -> RawResponse {
        request(
            found.port,
            method,
            path,
            &[cookie, "Sec-Fetch-Site: same-origin"],
        )
        .unwrap()
    }

    #[test]
    fn s21_24_monitor_id_header_on_chat_reply() {
        let (home, gateway, found) = start("s21_24_monitor_id_header");
        let bearer = format!("Authorization: Bearer {}", found.api_key);
        let asked = json!({"model": "no-such-model", "messages": [
            {"role": "user", "content": format!("my key is {}", found.api_key)}
        ]});
        let answer = post(
            found.port,
            "/v1/chat/completions",
            &[bearer.as_str(), "Content-Type: application/json"],
            &asked.to_string(),
        )
        .unwrap();
        assert!(answer.status >= 400, "{}", answer.status);
        let id = answer.header("x-runvil-monitor-id").unwrap().to_owned();
        assert!(id.starts_with("mon-") && id.len() == 36, "{id}");
        let message = answer.json().unwrap()["error"]["message"].clone();
        // A body that is not a JSON object is not recorded.
        let not_object = post(
            found.port,
            "/v1/chat/completions",
            &[bearer.as_str(), "Content-Type: application/json"],
            "[1]",
        )
        .unwrap();
        assert_eq!(not_object.status, 400);
        assert!(not_object.header("x-runvil-monitor-id").is_none());

        let cookie = cookie(&found);
        let listed = as_page(&found, &cookie, "GET", "/admin/requests");
        assert_eq!(listed.status, 200);
        let listed = listed.json().unwrap();
        assert_eq!(listed["status"], "idle");
        assert_eq!(listed["enabled"], true);
        let entries = listed["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        let row = &entries[0];
        assert_eq!(row["id"], id.as_str());
        assert_eq!(row["status"], "error");
        assert_eq!(row["with_key"], true);
        assert_eq!(row["model"], "no-such-model");
        assert_eq!(row["error"], message);
        assert_eq!(row["prompt_preview"], "user: my key is <redacted>");

        let full = as_page(&found, &cookie, "GET", &format!("/admin/requests/{id}"));
        assert_eq!(full.status, 200);
        let full = full.json().unwrap();
        assert_eq!(full["prompt"], "user: my key is <redacted>");
        assert_eq!(full["reply"], "");
        let unknown = as_page(
            &found,
            &cookie,
            "GET",
            "/admin/requests/mon-ffffffffffffffffffffffffffffffff",
        );
        assert_eq!(unknown.status, 404);
        assert_eq!(
            unknown.json().unwrap()["error"]["code"],
            "request_not_found"
        );

        // The key alone, no credential, another website: refused.
        for (method, path) in [
            ("GET", "/admin/requests".to_owned()),
            ("GET", format!("/admin/requests/{id}")),
            ("DELETE", "/admin/requests".to_owned()),
        ] {
            let key = request(found.port, method, &path, &[bearer.as_str()]).unwrap();
            assert_eq!(key.status, 403, "{method} {path}");
            assert_eq!(key.json().unwrap()["error"]["code"], "sign_in_required");
            let nothing = request(found.port, method, &path, &[]).unwrap();
            assert_eq!(nothing.status, 401, "{method} {path}");
            let foreign = request(
                found.port,
                method,
                &path,
                &[
                    cookie.as_str(),
                    "Origin: https://elsewhere.example",
                    "Sec-Fetch-Site: cross-site",
                ],
            )
            .unwrap();
            assert_eq!(foreign.status, 403, "{method} {path}");
            assert_eq!(
                foreign.json().unwrap()["error"]["code"],
                "origin_not_allowed"
            );
        }

        // Clearing drops the finished row.
        let cleared = as_page(&found, &cookie, "DELETE", "/admin/requests");
        assert_eq!(cleared.status, 200);
        assert_eq!(cleared.json().unwrap(), json!({"cleared": true}));
        let after: Value = as_page(&found, &cookie, "GET", "/admin/requests")
            .json()
            .unwrap();
        assert_eq!(after["entries"], json!([]));
        finish(home, gateway);
    }

    #[test]
    fn s21_14_s21_15_completions_responses_and_messages_are_recorded() {
        let (home, gateway, found) = start("s21_14_completions_and_responses_recorded");
        let bearer = format!("Authorization: Bearer {}", found.api_key);
        let asked = [
            (
                "/v1/completions",
                json!({"model": "no-such-model", "prompt": "Once upon"}),
            ),
            (
                "/v1/responses",
                json!({"model": "no-such-model", "input": "Hello there"}),
            ),
            (
                "/v1/messages",
                json!({"model": "no-such-model", "max_tokens": 5,
                    "messages": [{"role": "user", "content": "Good day"}]}),
            ),
        ];
        let mut ids = Vec::new();
        for (route, body) in &asked {
            let answer = post(found.port, route, &[bearer.as_str()], &body.to_string()).unwrap();
            assert_eq!(answer.status, 404, "{route}: {}", answer.text());
            ids.push(answer.header("x-runvil-monitor-id").unwrap().to_owned());
        }
        let cookie = cookie(&found);
        let listed: Value = as_page(&found, &cookie, "GET", "/admin/requests")
            .json()
            .unwrap();
        let entries = listed["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 3, "{listed}");
        for ((route, _), id) in asked.iter().zip(&ids) {
            let row = entries.iter().find(|row| row["id"] == id.as_str()).unwrap();
            assert_eq!(row["route"], *route);
            assert_eq!(row["status"], "error");
            assert_eq!(row["model"], "no-such-model");
        }
        let previews: Vec<&str> = entries
            .iter()
            .map(|row| row["prompt_preview"].as_str().unwrap())
            .collect();
        assert!(previews.contains(&"Once upon"), "{previews:?}");
        assert!(previews.contains(&"user: Hello there"), "{previews:?}");
        assert!(
            previews.iter().any(|preview| preview.contains("Good day")),
            "{previews:?}"
        );
        finish(home, gateway);
    }
}
