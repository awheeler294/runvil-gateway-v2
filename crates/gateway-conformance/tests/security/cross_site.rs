//! The cross-site check for every request, from outside (S-3.18): a request
//! whose `Origin` is not the Gateway's own address is refused with 403
//! `origin_not_allowed` on every route, whatever key or cookie it carries,
//! and changes nothing; the page itself, Workshop (bearer key, no `Origin`
//! or `Sec-Fetch-*`, C-8.4), the Harness client and plain programs keep
//! working.

use serde_json::json;

use super::tests::{CHANGING, cookie, finish, nothing_changed, send, start};

/// The model entry routes named by `?name=` (E-1.8, E-1.9, E-1.13).
const ENTRY_LISTS: [&str; 3] = ["/admin/local-models", "/admin/models", "/admin/stt-models"];

#[test]
fn s3_18_a_request_from_another_website_is_refused_on_every_route_kind() {
    let (home, gateway, found) = start("s3_18_a_request_from_another_website_is_refused");
    let cookie = cookie(&found);
    let bearer = found.bearer();
    let x_api_key = format!("x-api-key: {}", found.api_key);
    let auth = format!("/auth?key={}", found.api_key);
    // One of each access kind (open, key or cookie, this computer only,
    // the page's, the sign-in link), then every route that changes
    // something.
    let mut routes: Vec<(&str, &str, Option<&str>)> = vec![
        ("GET", "/health", None),
        ("GET", "/v1/models", None),
        ("GET", "/v1/models/", None),
        ("GET", "/v1/models/org/name:Q4_K_M", None),
        ("GET", "/admin/model-chat-template?model=m", None),
        ("GET", "/admin/status", None),
        ("GET", "/admin/system", None),
        ("GET", "/admin/config", None),
        ("GET", "/admin/config-pending", None),
        ("GET", "/admin/config-dirty", None),
        ("GET", "/admin/settings/server", None),
        ("GET", "/admin/local-models", None),
        ("GET", "/admin/models", None),
        ("GET", "/admin/stt-models", None),
        ("GET", "/admin/endpoints/e", None),
        ("GET", "/admin/aliases", None),
        ("GET", "/admin/aliases/a", None),
        ("GET", "/admin/profiles/p", None),
        ("GET", "/admin/env", None),
        ("GET", "/admin/hf/token", None),
        ("GET", "/admin/secrets", None),
        ("GET", "/admin/hf/relay/000000000000/api/models", None),
        ("GET", "/admin/library", None),
        ("GET", "/admin/folders", None),
        ("GET", "/admin/folders/suggested", None),
        ("GET", "/admin/caches", None),
        ("GET", "/admin/caches/hf_hub", None),
        ("GET", "/admin/downloads", None),
        ("GET", "/openapi.json", None),
        ("GET", "/config/", None),
        ("GET", "/config/app.js", None),
        ("GET", "/docs", None),
        ("GET", auth.as_str(), None),
    ];
    routes.extend(CHANGING);
    let credentials = [
        vec![],
        vec![bearer.as_str()],
        vec![x_api_key.as_str()],
        vec![cookie.as_str(), "Sec-Fetch-Site: cross-site"],
        vec![cookie.as_str(), "Sec-Fetch-Site: same-origin"],
    ];
    for (method, path, body) in routes {
        for credential in &credentials {
            for origin in ["http://evil.example", "null"] {
                let origin_header = format!("Origin: {origin}");
                let mut headers = credential.clone();
                headers.push(&origin_header);
                if body.is_some() {
                    headers.push("Content-Type: application/json");
                }
                let answer = send(&found, method, path, &headers, body);
                assert_eq!(answer.status, 403, "{method} {path} {headers:?}");
                assert_eq!(answer.header("content-type"), Some("application/json"));
                assert_eq!(answer.header("set-cookie"), None);
                let message = format!(
                    "Requests from {origin} are not allowed: add it to server.cors_origins to let that website call the Gateway."
                );
                let mut found_body = answer.json().unwrap();
                // The settings routes also list the request as a whole
                // (E-1.5); nothing else differs.
                let listed = found_body["error"]
                    .as_object_mut()
                    .unwrap()
                    .remove("errors");
                let settings_route = path.split('?').next().is_some_and(|bare| {
                    bare.starts_with("/admin/config")
                        || bare.starts_with("/admin/settings/")
                        || ENTRY_LISTS.contains(&bare)
                        || bare.starts_with("/admin/endpoints/")
                        || bare.starts_with("/admin/aliases")
                        || bare.starts_with("/admin/profiles/")
                        || bare == "/admin/hf/token"
                        || bare.starts_with("/admin/secrets")
                        || (bare == "/admin/profiles" && method == "POST")
                });
                assert_eq!(
                    listed,
                    settings_route
                        .then(|| json!([{"pointer": "", "message": message, "hint": null}])),
                    "{method} {path} {headers:?}"
                );
                assert_eq!(
                    found_body,
                    json!({"error": {
                        "message": message,
                        "type": "authentication_error",
                        "code": "origin_not_allowed",
                    }}),
                    "{method} {path} {headers:?}"
                );
            }
        }
    }
    nothing_changed(&found);
    finish(home, gateway);
}

#[test]
fn s3_18_the_page_workshop_and_programs_keep_working() {
    let (home, gateway, found) = start("s3_18_the_page_workshop_and_programs_keep_working");
    let cookie = cookie(&found);
    let bearer = found.bearer();
    let own = format!("Origin: http://127.0.0.1:{}", found.port);
    let preview = Some(r#"{"repo": "org/repo"}"#);
    let json_type = "Content-Type: application/json";
    // The page in a browser: its reads carry no Origin, its posts its own.
    let reads = [cookie.as_str(), "Sec-Fetch-Site: same-origin"];
    let answer = send(&found, "GET", "/admin/status", &reads, None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let posts = [
        cookie.as_str(),
        "Sec-Fetch-Site: same-origin",
        own.as_str(),
        json_type,
    ];
    let answer = send(
        &found,
        "POST",
        "/admin/library/remove-preview",
        &posts,
        preview,
    );
    assert!(![401, 403].contains(&answer.status), "{}", answer.text());
    let answer = send(&found, "GET", "/config/", &["Sec-Fetch-Site: none"], None);
    assert_eq!(answer.status, 200);
    // Workshop's server, for itself and for the page in its panel: the
    // bearer key, `application/json` on a body, no Origin or Sec-Fetch-*.
    for path in ["/admin/status", "/config/", "/v1/models"] {
        let answer = send(&found, "GET", path, &[bearer.as_str()], None);
        assert_eq!(answer.status, 200, "{path}");
    }
    // A page file may be over C-2.2's 64 KiB: the panel reads it without
    // that limit (C-8.1).
    let answer = gateway_conformance::http::request_within(
        found.port,
        "GET",
        "/config/app.css",
        &[bearer.as_str()],
        gateway_conformance::http::PAGE_FILE_LIMIT,
    )
    .unwrap();
    assert_eq!(answer.status, 200, "/config/app.css");
    let workshop = [bearer.as_str(), json_type];
    let answer = send(
        &found,
        "POST",
        "/admin/library/remove-preview",
        &workshop,
        preview,
    );
    assert!(![401, 403].contains(&answer.status), "{}", answer.text());
    // Plain programs and curl: no headers at all.
    for path in ["/health", "/config/"] {
        let answer = send(&found, "GET", path, &[], None);
        assert_eq!(answer.status, 200, "{path}");
    }
    finish(home, gateway);
}

#[test]
fn s3_18_an_empty_origin_is_refused_and_named_as_two_quotes() {
    // An `Origin` header that is present counts whatever its value; an
    // empty one never matches and is named `""` (D-136).
    let (home, gateway, found) = start("s3_18_an_empty_origin_is_refused");
    let bearer = found.bearer();
    let mut routes: Vec<(&str, &str, Option<&str>)> = vec![
        ("GET", "/health", None),
        ("GET", "/v1/models", None),
        ("GET", "/admin/status", None),
    ];
    routes.extend(CHANGING.iter().take(3));
    for (method, path, body) in routes {
        for origin in ["Origin:", "Origin:   "] {
            let mut headers = vec![bearer.as_str(), origin];
            if body.is_some() {
                headers.push("Content-Type: application/json");
            }
            let answer = send(&found, method, path, &headers, body);
            assert_eq!(answer.status, 403, "{method} {path} {headers:?}");
            let found_body = answer.json().unwrap();
            assert_eq!(
                found_body["error"]["message"],
                r#"Requests from "" are not allowed: add it to server.cors_origins to let that website call the Gateway."#,
                "{method} {path} {headers:?}"
            );
            assert_eq!(found_body["error"]["code"], "origin_not_allowed");
        }
    }
    nothing_changed(&found);
    finish(home, gateway);
}
