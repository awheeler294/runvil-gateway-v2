//! The page as a browser and the installer's smoke test reach it: its files
//! under `/config/` with the browser protections, without a key from this
//! computer, and signing in through the Settings URL (C-8.1, C-8.3, C-10.2,
//! S-3.2, S-3.3, S-3.13).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;

    use gateway_conformance::discovery::{Discovery, discovery_path, start_live};
    use gateway_conformance::http::{PAGE_FILE_LIMIT, RawResponse, exchange, request_within};
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};
    use serde_json::json;

    const COOKIE: &str = "runvil-gateway-session";

    fn start(test: &str) -> (TestHome, RunningGateway, Discovery) {
        let home = TestHome::new(test).unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        (home, gateway, found)
    }

    fn finish(home: TestHome, gateway: RunningGateway) {
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    fn get(found: &Discovery, path: &str, headers: &[&str]) -> RawResponse {
        // The page's files are read as a browser or Workshop's panel reads
        // them, without Workshop's discovery limit (C-2.2).
        request_within(found.port, "GET", path, headers, PAGE_FILE_LIMIT).unwrap()
    }

    /// Every `src` and `href` value in `html`.
    fn asset_urls(html: &str) -> Vec<String> {
        let mut urls = Vec::new();
        for attribute in ["src=\"", "href=\""] {
            for (at, _) in html.match_indices(attribute) {
                let rest = &html[at + attribute.len()..];
                urls.push(rest[..rest.find('"').unwrap()].to_owned());
            }
        }
        urls
    }

    /// A PNG's width and height, from its header.
    fn png_size(bytes: &[u8]) -> (u32, u32) {
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&bytes[12..16], b"IHDR");
        let number = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        (number(16), number(20))
    }

    /// The sign-in cookie `/auth` sets, as `name=value`.
    fn sign_in(found: &Discovery) -> String {
        let answer = get(found, &format!("/auth?key={}", found.api_key), &[]);
        assert_eq!(answer.status, 302, "{}", answer.text());
        let set = answer.header("set-cookie").unwrap();
        set.split(';').next().unwrap().to_owned()
    }

    #[test]
    fn c8_1_c10_2_s20_1_the_page_is_served_without_a_key_with_relative_assets() {
        let (home, gateway, found) =
            start("c8_1_c10_2_s20_1_the_page_is_served_without_a_key_with_relative_assets");
        // As the installer's smoke test fetches it: plain, no key.
        let page = get(&found, "/config/", &[]);
        assert_eq!(page.status, 200, "{}", page.text());
        assert_eq!(
            page.header("content-type"),
            Some("text/html; charset=utf-8")
        );
        let html = page.text();
        assert!(
            html.contains("<title>Runvil Gateway Config</title>"),
            "{html}"
        );
        // Nothing is written into the page for being opened (S-20.1).
        assert!(!html.contains(&found.api_key), "the page holds no key");
        let urls = asset_urls(&html);
        assert!(urls.contains(&"app.js".to_owned()), "{urls:?}");
        assert!(urls.contains(&"app.css".to_owned()), "{urls:?}");
        for url in &urls {
            assert!(!url.starts_with('/') && !url.contains(':'), "{url}");
            let asset = get(&found, &format!("/config/{url}"), &[]);
            assert_eq!(asset.status, 200, "{url}");
        }
        for (path, kind) in [
            ("/config/app.js", "text/javascript; charset=utf-8"),
            ("/config/app.css", "text/css; charset=utf-8"),
        ] {
            assert_eq!(get(&found, path, &[]).header("content-type"), Some(kind));
        }
        for (path, size) in [
            ("/config/icons/runvil-icon.png", (128, 128)),
            ("/config/icons/runvil-icon@2x.png", (256, 256)),
        ] {
            let icon = get(&found, path, &[]);
            assert_eq!(icon.status, 200, "{path}");
            assert_eq!(icon.header("content-type"), Some("image/png"));
            assert_eq!(png_size(&icon.body), size, "{path}");
        }
        let missing = get(&found, "/config/nope.js", &[]);
        assert_eq!(missing.status, 404);
        assert_eq!(
            missing.json().unwrap()["error"]["code"],
            json!("route_not_found")
        );
        finish(home, gateway);
    }

    #[test]
    fn c8_1_config_without_its_slash_redirects_to_the_page() {
        let (home, gateway, found) = start("c8_1_config_without_its_slash_redirects_to_the_page");
        let answer = get(&found, "/config", &[]);
        assert_eq!(answer.status, 302);
        assert_eq!(answer.header("location"), Some("/config/"));
        assert_eq!(answer.header("content-length"), Some("0"));
        finish(home, gateway);
    }

    #[test]
    fn s3_13_s20_1_the_page_has_the_browser_protections_and_no_inline_script() {
        let (home, gateway, found) =
            start("s3_13_s20_1_the_page_has_the_browser_protections_and_no_inline_script");
        let page = get(&found, "/config/", &[]);
        for (name, value) in [
            (
                "content-security-policy",
                "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
            ),
            ("x-frame-options", "DENY"),
            ("referrer-policy", "no-referrer"),
            ("cache-control", "no-store"),
            ("x-content-type-options", "nosniff"),
            (
                "permissions-policy",
                "camera=(), microphone=(), geolocation=()",
            ),
        ] {
            assert_eq!(page.header(name), Some(value), "{name}");
        }
        let html = page.text().to_ascii_lowercase();
        assert_eq!(
            html.matches("<script").count(),
            html.matches("<script src=").count()
        );
        // No inline event handler (` on<name>=`) and no `javascript:` link.
        let handler = html.match_indices(" on").any(|(at, _)| {
            let rest = &html[at + 3..];
            let name = rest.len()
                - rest
                    .trim_start_matches(|c: char| c.is_ascii_lowercase())
                    .len();
            name > 0 && rest[name..].trim_start().starts_with('=')
        });
        assert!(!handler && !html.contains("javascript:"), "{html}");
        for path in [
            "/config/app.js",
            "/config/app.css",
            "/config/icons/runvil-icon.png",
        ] {
            let file = get(&found, path, &[]);
            assert_eq!(file.header("x-content-type-options"), Some("nosniff"));
        }
        finish(home, gateway);
    }

    #[test]
    fn s3_2_c10_2_s3_18_a_keyless_browser_request_from_another_site_is_refused() {
        let (home, gateway, found) =
            start("s3_2_c10_2_s3_18_a_keyless_browser_request_from_another_site_is_refused");
        let origin = format!("Origin: http://127.0.0.1:{}", found.port);
        for headers in [
            &["Sec-Fetch-Site: none"][..],
            &["Sec-Fetch-Site: same-origin", origin.as_str()][..],
        ] {
            assert_eq!(get(&found, "/config/", headers).status, 200, "{headers:?}");
        }
        for (headers, message) in [
            (
                &["Sec-Fetch-Site: cross-site"][..],
                "An API key is required: cross-site browser requests need a key.",
            ),
            (
                &["Sec-Fetch-Site: same-site"][..],
                "An API key is required: cross-site browser requests need a key.",
            ),
        ] {
            let answer = get(&found, "/config/", headers);
            assert_eq!(answer.status, 401, "{headers:?}");
            assert_eq!(answer.header("www-authenticate"), Some("Bearer"));
            assert_eq!(
                answer.json().unwrap(),
                json!({"error": {"message": message, "type": "authentication_error", "code": "unauthorized"}})
            );
        }
        // Another website's Origin is refused first by S-3.18, for every
        // request (it was S-3.2's 401 before S-3.18 was built).
        let answer = get(&found, "/config/", &["Origin: http://evil.example"]);
        assert_eq!(answer.status, 403);
        assert_eq!(
            answer.json().unwrap(),
            json!({"error": {"message": "Requests from http://evil.example are not allowed: add it to server.cors_origins to let that website call the Gateway.", "type": "authentication_error", "code": "origin_not_allowed"}})
        );
        let wrong = get(&found, "/config/", &["Authorization: Bearer wrong"]);
        assert_eq!(wrong.status, 401);
        assert_eq!(get(&found, "/config/", &[&found.bearer()]).status, 200);
        finish(home, gateway);
    }

    #[test]
    fn c1_5_s3_5_the_page_and_the_sign_in_link_refuse_a_foreign_host() {
        let (home, gateway, found) =
            start("c1_5_s3_5_the_page_and_the_sign_in_link_refuse_a_foreign_host");
        let port = found.port;
        let auth = format!("/auth?key={}", found.api_key);
        for host in [
            format!(
                "Host: evil.example:{port}
"
            ),
            format!(
                "Host: 127.0.0.1:{}
",
                port.wrapping_add(1)
            ),
            String::new(),
        ] {
            for path in ["/config", "/config/", "/config/app.js", auth.as_str()] {
                let answer = exchange(
                    port,
                    &format!(
                        "GET {path} HTTP/1.0
{host}
"
                    ),
                )
                .unwrap();
                assert_eq!(answer.status, 403, "{path} {host:?}");
                assert!(answer.body.is_empty(), "{path} {host:?}: {}", answer.text());
                assert_eq!(answer.header("content-length"), Some("0"));
                assert_eq!(answer.header("set-cookie"), None);
            }
        }
        finish(home, gateway);
    }

    #[test]
    fn s3_3_c8_3_the_settings_url_signs_in_with_a_cookie() {
        let (home, gateway, found) = start("s3_3_c8_3_the_settings_url_signs_in_with_a_cookie");
        let answer = get(&found, &format!("/auth?key={}", found.api_key), &[]);
        assert_eq!(answer.status, 302, "{}", answer.text());
        assert_eq!(answer.header("location"), Some("/config/"));
        assert_eq!(answer.header("cache-control"), Some("no-store"));
        let set = answer.header("set-cookie").unwrap();
        let (pair, attributes) = set.split_once(';').unwrap();
        assert_eq!(attributes, " HttpOnly; SameSite=Lax; Path=/");
        let value = pair.strip_prefix(&format!("{COOKIE}=")).unwrap();
        assert!(
            !value.is_empty() && !value.contains(&found.api_key),
            "{set}"
        );
        // The cookie in place of the key, from the page itself.
        let cookie = format!("Cookie: {pair}");
        for site in ["Sec-Fetch-Site: same-origin", "Sec-Fetch-Site: none"] {
            let status = get(&found, "/admin/status", &[&cookie, site]);
            assert_eq!(status.status, 200, "{site}: {}", status.text());
        }
        // Not without Sec-Fetch-Site, nor from another site.
        for headers in [
            &[cookie.as_str()][..],
            &[cookie.as_str(), "Sec-Fetch-Site: cross-site"][..],
            &[cookie.as_str(), "Sec-Fetch-Site: same-site"][..],
        ] {
            assert_eq!(
                get(&found, "/admin/status", headers).status,
                401,
                "{headers:?}"
            );
        }
        finish(home, gateway);
    }

    #[test]
    fn s3_3_a_missing_or_wrong_key_signs_nobody_in() {
        let (home, gateway, found) = start("s3_3_a_missing_or_wrong_key_signs_nobody_in");
        for path in ["/auth", "/auth?key=", "/auth?key=wrong"] {
            let answer = get(&found, path, &[&found.bearer()]);
            assert_eq!(answer.status, 401, "{path}");
            assert_eq!(answer.header("set-cookie"), None, "{path}");
            assert_eq!(
                answer.json().unwrap()["error"]["code"],
                json!("unauthorized")
            );
        }
        finish(home, gateway);
    }

    #[test]
    fn s3_3_a_cookie_made_before_a_restart_is_ignored() {
        let home = TestHome::new("s3_3_a_cookie_made_before_a_restart_is_ignored").unwrap();
        let (gateway, first) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        let cookie = format!("Cookie: {}", sign_in(&first));
        let site = "Sec-Fetch-Site: same-origin";
        assert_eq!(get(&first, "/admin/status", &[&cookie, site]).status, 200);
        gateway.kill().unwrap();
        // A killed Gateway leaves its file behind; the next launch replaces it.
        fs::remove_file(discovery_path(&home)).unwrap();
        let (gateway, second) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        assert_eq!(second.api_key, first.api_key);
        let answer = get(&second, "/admin/status", &[&cookie, site]);
        assert_eq!(answer.status, 401, "{}", answer.text());
        let again = format!("Cookie: {}", sign_in(&second));
        assert_eq!(get(&second, "/admin/status", &[&again, site]).status, 200);
        finish(home, gateway);
    }
}
