//! The `/docs` page from outside (E-2.4, E-2.1, decisions 520 and 521): it
//! is served with the Settings page's headers (S-3.13), loads nothing from
//! another site, opens without a key from this computer like `/config/`
//! while its data needs the sign-in cookie, and is in the OpenAPI document.

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{PAGE_FILE_LIMIT, RawResponse, request_within};

use super::tests::{cookie, finish, start};

/// `GET path` with `headers`, read as a browser reads the page's files.
fn get(found: &Discovery, path: &str, headers: &[&str]) -> RawResponse {
    request_within(found.port, "GET", path, headers, PAGE_FILE_LIMIT).unwrap()
}

/// Every `src` and `href` value in `html`.
fn addresses(html: &str) -> Vec<String> {
    let mut found = Vec::new();
    for attribute in ["src=\"", "href=\""] {
        for (at, _) in html.match_indices(attribute) {
            let rest = &html[at + attribute.len()..];
            found.push(rest[..rest.find('"').unwrap()].to_owned());
        }
    }
    found
}

#[test]
fn e2_4_docs_page_has_the_settings_page_headers() {
    let (home, gateway, found) = start("e2_4_docs_page_has_the_settings_page_headers");
    // As a browser on this computer opens it, with no key and no cookie.
    for headers in [
        &[][..],
        &["Sec-Fetch-Site: none"][..],
        &["Sec-Fetch-Site: same-origin"][..],
    ] {
        let page = get(&found, "/docs", headers);
        assert_eq!(page.status, 200, "{headers:?}: {}", page.text());
        assert_eq!(
            page.header("content-type"),
            Some("text/html; charset=utf-8")
        );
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
        let html = page.text();
        assert!(html.contains("<title>Runvil Gateway API</title>"), "{html}");
        assert!(!html.contains(&found.api_key), "the page holds no key");
        let lower = html.to_ascii_lowercase();
        assert_eq!(
            lower.matches("<script").count(),
            lower.matches("<script src=").count(),
            "no inline script (S-20.1)"
        );
        assert!(!lower.contains("javascript:"), "{html}");
    }
    finish(home, gateway);
}

#[test]
fn e2_4_docs_page_loads_nothing_from_another_site() {
    let (home, gateway, found) = start("e2_4_docs_page_loads_nothing_from_another_site");
    let html = get(&found, "/docs", &[]).text();
    let found_addresses = addresses(&html);
    assert!(
        found_addresses.contains(&"/config/docs.js".to_owned()),
        "{found_addresses:?}"
    );
    assert!(
        found_addresses.contains(&"/config/docs.css".to_owned()),
        "{found_addresses:?}"
    );
    for address in &found_addresses {
        // The Gateway's own files only: a path under `/config/`, never
        // another address or scheme.
        assert!(
            address.starts_with("/config/") && !address.contains(':') && !address.contains("//"),
            "{address}"
        );
        let file = get(&found, address, &[]);
        assert_eq!(file.status, 200, "{address}");
        assert_eq!(file.header("x-content-type-options"), Some("nosniff"));
    }
    // Its styles fetch nothing: no `@import` and no outside `url(...)`.
    let styles = get(&found, "/config/docs.css", &[])
        .text()
        .to_ascii_lowercase();
    assert!(!styles.contains("@import"), "docs.css imports nothing");
    for outside in ["url(http", "url(\"http", "url('http", "url(//"] {
        assert!(!styles.contains(outside), "{outside} in docs.css");
    }
    finish(home, gateway);
}

#[test]
fn e2_4_s20_3_docs_opens_without_the_cookie_and_its_data_needs_it() {
    let (home, gateway, found) =
        start("e2_4_s20_3_docs_opens_without_the_cookie_and_its_data_needs_it");
    let site = "Sec-Fetch-Site: same-origin";
    // Without the cookie the page opens, and its two reads are refused, so
    // it shows S-20.3's words (decision 521).
    assert_eq!(get(&found, "/docs", &[site]).status, 200);
    for path in ["/openapi.json", "/admin/schema"] {
        assert_eq!(get(&found, path, &[site]).status, 401, "{path}");
    }
    // After Settings was opened from the tray, the same browser reads them.
    let cookie = cookie(&found);
    assert_eq!(get(&found, "/docs", &[&cookie, site]).status, 200);
    for path in ["/openapi.json", "/admin/schema"] {
        let answer = get(&found, path, &[&cookie, site]);
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
    }
    finish(home, gateway);
}

#[test]
fn e2_1_docs_is_documented() {
    let (home, gateway, found) = start("e2_1_docs_is_documented");
    let answer = get(&found, "/openapi.json", &[&found.bearer()]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let document = answer.json().unwrap();
    let operation = &document["paths"]["/docs"]["get"];
    assert_eq!(operation["operationId"], "get_docs_page", "{operation}");
    assert_eq!(operation["x-this-computer-only"], true);
    assert_eq!(operation["x-applies"], "none");
    assert_eq!(operation["x-destructive"], false);
    assert!(
        operation["responses"]["200"]["content"]["text/html"].is_object(),
        "{operation}"
    );
    assert_eq!(document["paths"]["/docs"].as_object().unwrap().len(), 1);
    finish(home, gateway);
}
