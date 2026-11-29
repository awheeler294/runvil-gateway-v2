//! Searches answered by the fake, and the route's own refusals
//! (milestone 16.27).

use std::fs;

use gateway_conformance::discovery::log_path;
use gateway_fakes::provider::brave_result;
use serde_json::json;

use super::setup::{KEY, SEARCH_KEY, Setup, files, refusal, section};

#[test]
fn c6_2_s23_8_c11_2_without_the_section_the_route_is_404_not_found() {
    let setup = Setup::new("c6_2_s23_8_without_the_section_404", Vec::new(), "");
    let bearer = setup.found.bearer();
    for headers in [vec![bearer.as_str()], vec![]] {
        let answer = setup.search(&headers, &json!({"query": "rust"}));
        let (status, kind, code, message) = refusal(&answer);
        assert_eq!(
            (status, kind.as_str(), code.as_str()),
            (404, "invalid_request_error", "not_found"),
            "{}",
            answer.text()
        );
        assert!(message.starts_with("web_search: "), "{message}");
    }
    assert!(setup.sent().is_empty());
    setup.finish();
}

#[test]
fn c6_2_s23_9_a_blank_query_is_400_malformed_request() {
    let setup = Setup::new("c6_2_a_blank_query_is_400", Vec::new(), &section(""));
    for body in [
        json!({"query": "   "}),
        json!({"query": "x".repeat(513)}),
        json!({"query": "x", "freshness": "yesterday"}),
        json!({"query": "x", "safesearch": "maybe"}),
        json!({"query": "x", "country": "USA"}),
        json!({"query": "x", "search_lang": "e"}),
        json!({"query": "x", "include_domains": ["https://a.example"]}),
        json!({"query": "x", "exclude_domains": ["a.example/path"]}),
        json!({"query": "x", "pages": 2}),
    ] {
        let answer = setup.search_keyed(&body);
        let (status, _, code, message) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (400, "malformed_request"),
            "{body}"
        );
        assert!(message.starts_with("web_search: "), "{message}");
    }
    assert!(setup.sent().is_empty(), "the provider was asked");
    setup.finish();
}

#[test]
fn s23_9_c11_2_with_no_key_the_route_is_503_upstream_unavailable() {
    let setup = Setup::new(
        "s23_9_with_no_key_503",
        Vec::new(),
        "\n[tools.web_search]\nprovider = \"brave\"\nbase_url = \"{fake}\"\n",
    );
    let answer = setup.search_keyed(&json!({"query": "rust"}));
    assert_eq!(
        refusal(&answer),
        (
            503,
            "server_error".to_owned(),
            "upstream_unavailable".to_owned(),
            "web_search: no API key is set for the search provider".to_owned()
        )
    );
    assert!(setup.sent().is_empty());
    setup.finish();
}

#[test]
fn s23_9_c6_1_s3_15_a_search_is_answered_through_the_provider_with_its_key() {
    let results = vec![
        json!({"url": "https://news.example/a?utm_source=feed&id=1"}),
        json!({"url": "javascript:alert(1)"}),
        json!({"url": "https://news.example/b"}),
        json!({"url": "https://news.example/c"}),
        json!({"url": "https://other.example/d"}),
    ];
    let setup = Setup::new(
        "s23_9_c6_1_a_search_is_answered",
        results,
        &section("default_safesearch = \"moderate\"\n"),
    );
    let answer = setup.search_keyed(&json!({
        "query": "  rust news  ", "count": 3, "freshness": "pw", "country": "DE",
        "search_lang": "de"
    }));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.header("content-type"), Some("application/json"));
    let item = |url: &str, site: &str| {
        json!({"title": "", "url": url, "description": "", "site_name": site,
               "extra_snippets": []})
    };
    assert_eq!(
        answer.json().unwrap(),
        json!({"query": "rust news", "results": [
            item("https://news.example/a?id=1", "news.example"),
            item("https://news.example/b", "news.example"),
            item("https://other.example/d", "other.example"),
        ]})
    );
    assert!(!answer.text().contains(SEARCH_KEY));
    let sent = setup.sent();
    assert_eq!(sent.len(), 1, "asked once");
    assert_eq!(sent[0].method, "GET");
    assert_eq!(
        sent[0].target,
        "/res/v1/web/search?q=rust+news&count=9&freshness=pw&safesearch=moderate&country=DE&search_lang=de&extra_snippets=true"
    );
    assert_eq!(sent[0].header("x-subscription-token"), Some(SEARCH_KEY));
    // The Gateway's own key and the caller's headers are not passed on.
    assert!(sent[0].header("authorization").is_none());
    assert!(!sent[0].headers.values().any(|value| value.contains(KEY)));
    let log = fs::read_to_string(log_path(&setup.home)).unwrap_or_default();
    assert!(!log.contains(SEARCH_KEY), "{log}");
    setup.finish();
}

#[test]
fn s23_9_the_provider_is_never_asked_for_more_than_20_results() {
    // Owner question 1, answered as recommended for now: the fake, like
    // Brave, refuses a count above 20.
    let results = (0..30)
        .map(|n| json!({"url": format!("https://site{n}.example/")}))
        .collect();
    let setup = Setup::new(
        "s23_9_never_more_than_20",
        results,
        &section("max_count = 255\n"),
    );
    let answer = setup.search_keyed(&json!({"query": "rust", "count": 100}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["results"].as_array().unwrap().len(),
        30
    );
    assert!(
        setup.sent()[0].target.contains("&count=20&"),
        "{}",
        setup.sent()[0].target
    );
    setup.finish();
}

#[test]
fn s3_2_s3_18_c6_1_keyless_from_this_computer_refused_from_another_website() {
    let results = vec![json!({"url": "https://a.example/"})];
    let setup = Setup::new("s3_2_s3_18_web_search_keyless", results, &section(""));
    let body = json!({"query": "rust"});
    // A program on this computer, no key (S-3.2).
    for headers in [&[][..], &["Sec-Fetch-Site: none"][..]] {
        let answer = setup.search(headers, &body);
        assert_eq!(answer.status, 200, "{headers:?}: {}", answer.text());
    }
    let asked = setup.sent().len();
    // Another website, with or without the key (S-3.18).
    let bearer = setup.found.bearer();
    for credential in [vec![], vec![bearer.as_str()]] {
        for origin in ["Origin: http://evil.example", "Origin: null"] {
            let mut headers = credential.clone();
            headers.push(origin);
            let answer = setup.search(&headers, &body);
            let (status, _, code, _) = refusal(&answer);
            assert_eq!((status, code.as_str()), (403, "origin_not_allowed"));
        }
    }
    // A browser's cross-site request with no key (S-3.2).
    let answer = setup.search(&["Sec-Fetch-Site: cross-site"], &body);
    assert_eq!(answer.status, 401, "{}", answer.text());
    assert_eq!(
        setup.sent().len(),
        asked,
        "a refused request reached the provider"
    );
    // The page's own address is the Gateway's: let through.
    let own = format!("Origin: http://127.0.0.1:{}", setup.found.port);
    assert_eq!(setup.search(&[&own], &body).status, 200);
    setup.finish();
}

#[test]
fn s23_8_s2_9_s2_13_s3_15_a_section_and_key_staged_take_effect_at_apply_and_the_key_stays_hidden() {
    let results = vec![json!({"url": "https://a.example/"})];
    let setup = Setup::new("s23_8_s2_9_section_and_key_at_apply", results, "");
    let body = json!({"query": "rust"});
    assert_eq!(setup.search_keyed(&body).status, 404);
    let address = format!("{}/res/v1", setup.fake.url());
    let path = setup.revised("/admin/settings/tools.web_search");
    let staged = setup.send(
        "PUT",
        &path,
        Some(&json!({"provider": "brave", "base_url": address})),
    );
    assert_eq!(staged.status, 200, "{}", staged.text());
    // Staged only: nothing changes before the apply.
    assert_eq!(setup.search_keyed(&body).status, 404);
    setup.apply();
    assert_eq!(
        refusal(&setup.search_keyed(&body)).2,
        "upstream_unavailable"
    );
    let path = setup.revised("/admin/secrets/tools.web_search.api_key");
    let keyed = setup.send("PUT", &path, Some(&json!({"value": SEARCH_KEY})));
    assert_eq!(keyed.status, 200, "{}", keyed.text());
    assert_eq!(
        refusal(&setup.search_keyed(&body)).2,
        "upstream_unavailable"
    );
    setup.apply();
    let answer = setup.search_keyed(&body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let sent = setup.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].header("x-subscription-token"), Some(SEARCH_KEY));
    // Saved encrypted: no answer and no file of the Gateway's home, the
    // log included, holds it.
    let answers = [staged.text(), keyed.text(), answer.text()];
    assert!(answers.iter().all(|text| !text.contains(SEARCH_KEY)));
    for (path, bytes) in files(setup.home.root()) {
        assert!(
            !bytes
                .windows(SEARCH_KEY.len())
                .any(|window| window == SEARCH_KEY.as_bytes()),
            "{}",
            path.display()
        );
    }
    setup.finish();
}

#[test]
fn s23_9_c6_1_titles_descriptions_snippets_age_and_site_name_come_back_cleaned() {
    // Milestones 16.38 and 19.15: Brave's `title`, `description`,
    // `extra_snippets`, `age` and `profile.name`, cleaned by step 4. The
    // fake, like Brave, sends snippets only when asked with
    // `extra_snippets=true` (decision 531). With no `profile.name`,
    // `site_name` is the link's host (decision 495).
    let snippets: Vec<String> = (0..10).map(|n| format!("<i>s{n}</i>")).collect();
    let mut first = brave_result(
        "https://news.example/a",
        "  <b>Rust</b> &amp;\n you ",
        "The <strong>Rust</strong>   language &#39;24&hellip;",
        &[],
    );
    first["extra_snippets"] = json!(snippets);
    first["age"] = json!(" 2 <b>days</b>\n ago ");
    first["profile"] = json!({"name": "<b>News</b> &amp; Co", "long_name": "News and Company"});
    let mut long = brave_result(
        "https://b.example/",
        &"T".repeat(600),
        &"d".repeat(5000),
        &[&"x".repeat(2000)],
    );
    long["age"] = json!("a".repeat(100));
    long["profile"] = json!({"long_name": "B"});
    let setup = Setup::new("s23_9_c6_1_cleaned_text", vec![first, long], &section(""));
    let answer = setup.search_keyed(&json!({"query": "rust"}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let kept: Vec<String> = (0..8).map(|n| format!("s{n}")).collect();
    assert_eq!(
        answer.json().unwrap(),
        json!({"query": "rust", "results": [
            {"title": "Rust & you", "url": "https://news.example/a",
             "description": "The Rust language '24\u{2026}", "age": "2 days ago",
             "site_name": "News & Co", "extra_snippets": kept},
            {"title": "T".repeat(512), "url": "https://b.example/",
             "description": "d".repeat(4096), "age": "a".repeat(64), "site_name": "b.example",
             "extra_snippets": ["x".repeat(1024)]},
        ]})
    );
    setup.finish();
}
