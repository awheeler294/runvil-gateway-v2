//! The OpenAPI document, `GET /openapi.json`, from outside: who may read it,
//! that it is the committed copy `docs/openapi.json`, and that every route
//! it lists is one the Gateway answers (E-2.1, E-2.5). The settings schema,
//! `GET /admin/schema` (E-2.3), is in `docs/schema.rs`; the `/docs` page
//! (E-2.4) in `docs/page.rs`.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::path::Path;

    use gateway_conformance::discovery::{Discovery, start_live};
    use gateway_conformance::http::{PAGE_FILE_LIMIT, RawResponse, post, request, request_within};
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};
    use serde_json::Value;

    /// The methods tried on a documented path that does not serve them.
    const METHODS: [&str; 5] = ["PATCH", "PUT", "DELETE", "POST", "GET"];

    pub(super) fn start(test: &str) -> (TestHome, RunningGateway, Discovery) {
        let home = TestHome::new(test).unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        (home, gateway, found)
    }

    pub(super) fn finish(home: TestHome, gateway: RunningGateway) {
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    /// `GET /openapi.json` with `headers`.
    fn document(found: &Discovery, headers: &[&str]) -> RawResponse {
        request_within(found.port, "GET", "/openapi.json", headers, PAGE_FILE_LIMIT).unwrap()
    }

    /// The committed copy, with the line endings Git may have changed put
    /// back.
    fn committed() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/openapi.json");
        std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n")
    }

    /// The sign-in cookie `/auth` sets, as a `Cookie` header.
    pub(super) fn cookie(found: &Discovery) -> String {
        let path = format!("/auth?key={}", found.api_key);
        let answer = request(found.port, "GET", &path, &[]).unwrap();
        assert_eq!(answer.status, 302);
        let set = answer.header("set-cookie").unwrap();
        format!("Cookie: {}", set.split(';').next().unwrap())
    }

    #[test]
    fn e2_1_openapi_json_needs_the_key_or_the_cookie() {
        let (home, gateway, found) = start("e2_1_openapi_json_needs_the_key_or_the_cookie");
        assert_eq!(document(&found, &[]).status, 401);
        let x_api_key = format!("x-api-key: {}", found.api_key);
        let cookie = cookie(&found);
        for headers in [
            &[found.bearer().as_str()][..],
            &[x_api_key.as_str()][..],
            &[cookie.as_str(), "Sec-Fetch-Site: same-origin"][..],
        ] {
            let answer = document(&found, headers);
            assert_eq!(answer.status, 200, "{headers:?}: {}", answer.text());
            assert_eq!(answer.header("content-type"), Some("application/json"));
        }
        // The cookie alone counts only from the page itself (S-3.3).
        for headers in [
            &[cookie.as_str()][..],
            &[cookie.as_str(), "Sec-Fetch-Site: cross-site"][..],
            &[cookie.as_str(), "Sec-Fetch-Site: same-site"][..],
        ] {
            assert_eq!(document(&found, headers).status, 401, "{headers:?}");
        }
        finish(home, gateway);
    }

    #[test]
    fn e2_1_e2_5_openapi_json_is_the_committed_copy() {
        let (home, gateway, found) = start("e2_1_e2_5_openapi_json_is_the_committed_copy");
        let answer = document(&found, &[&found.bearer()]);
        assert_eq!(answer.status, 200, "{}", answer.text());
        let served = answer.text();
        assert!(
            served == committed(),
            "docs/openapi.json is not what the Gateway serves: run `cargo xtask docs`"
        );
        let value = answer.json().unwrap();
        assert_eq!(value["openapi"], "3.1.0");
        assert_eq!(value["info"]["version"], env!("CARGO_PKG_VERSION"));
        assert!(
            value.get("servers").is_none(),
            "the document names no address"
        );
        finish(home, gateway);
    }

    /// `pattern` with each `{name}` replaced by text a route accepts.
    fn filled(pattern: &str) -> String {
        pattern
            .split('/')
            .map(|part| if part.starts_with('{') { "x" } else { part })
            .collect::<Vec<_>>()
            .join("/")
    }

    /// Checks the path `item` documents is served, by calling its one
    /// operation, which must change nothing or refuse the body `{` first
    /// (`POST /models/unload` reads its body before it unloads, S-4.13).
    fn served_anyway(found: &Discovery, item: &Value, path: &str) {
        let operations = item.as_object().unwrap();
        assert_eq!(operations.len(), 1, "{path}");
        let (method, operation) = operations.iter().next().unwrap();
        let answer = match method.as_str() {
            "get" => {
                assert_eq!(operation["x-destructive"], false, "{path}");
                assert_eq!(operation["x-applies"], "none", "{path}");
                request(found.port, "GET", path, &[&found.bearer()]).unwrap()
            }
            "post" => {
                let answer = post(found.port, path, &[&found.bearer()], "{").unwrap();
                assert_eq!(answer.status, 400, "{path}: {}", answer.text());
                answer
            }
            other => panic!("{other} {path}"),
        };
        let refused =
            answer.status == 404 && answer.json().unwrap()["error"]["code"] == "route_not_found";
        assert!(!refused, "{method} {path}: {}", answer.text());
    }

    #[test]
    fn e2_5_every_documented_route_is_answered() {
        let (home, gateway, found) = start("e2_5_every_documented_route_is_answered");
        let answer = document(&found, &[&found.bearer()]);
        assert_eq!(answer.status, 200, "{}", answer.text());
        let value = answer.json().unwrap();
        let Value::Object(paths) = &value["paths"] else {
            panic!("the document has no paths: {value}");
        };
        assert!(paths.len() > 10, "{paths:?}");
        for (pattern, item) in paths {
            let served: Vec<String> = item
                .as_object()
                .unwrap()
                .keys()
                .map(|method| method.to_ascii_uppercase())
                .collect();
            let path = filled(pattern);
            let other = METHODS
                .iter()
                .find(|method| !served.iter().any(|served| served == *method));
            let Some(other) = other else {
                // Every method is served (`/admin/local-models`, E-1.8):
                // its read, which changes nothing, shows the path exists,
                // and each write sent without the revision is refused with
                // 428 before its body is read (E-1.2), staging nothing.
                let answer = request(found.port, "GET", &path, &[&found.bearer()]).unwrap();
                assert_eq!(answer.status, 200, "{pattern}: {}", answer.text());
                for method in served.iter().filter(|method| *method != "GET") {
                    let answer = request(found.port, method, &path, &[&found.bearer()]).unwrap();
                    assert_eq!(answer.status, 428, "{method} {pattern}: {}", answer.text());
                    assert_eq!(
                        answer.json().unwrap()["error"]["code"],
                        "config_revision_required",
                        "{method} {pattern}"
                    );
                }
                continue;
            };
            // A path the Gateway serves with other methods gets 405, never
            // 404, so each documented route exists without being called.
            let answer = request(found.port, other, &path, &[&found.bearer()]).unwrap();
            if answer.status == 404 {
                // llama-server's own paths answer 404 to every other
                // method (S-4.16): call the documented one instead, a read
                // or a chat with a body it refuses before anything.
                served_anyway(&found, item, &path);
                continue;
            }
            assert_eq!(answer.status, 405, "{other} {pattern}: {}", answer.text());
            let allow = answer.header("allow").unwrap_or_default().to_owned();
            for method in &served {
                assert!(allow.contains(method.as_str()), "{pattern}: {allow}");
            }
        }
        finish(home, gateway);
    }
}

#[cfg(test)]
#[path = "docs/schema.rs"]
mod schema;

#[cfg(test)]
#[path = "docs/page.rs"]
mod page;
