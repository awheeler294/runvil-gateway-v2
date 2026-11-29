//! The Harness client's `GatewaySearch` against the built Gateway (milestone
//! 16.29; C-17.1 layer 2, R-31): Runvil's real client at the pinned commit,
//! pointed at the test Gateway explicitly (C-1.6), with the fake search
//! provider behind the Gateway (never the real Brave). The scenarios of the
//! client's own search tests that a correct Gateway can produce: a search
//! with every option and one with none (C-6.1), the Gateway's refusals
//! (C-6.2, C-11.2) and the provider's failures (S-4.18) seen as the client's
//! backend error with the status and body. (A stalled, cut off, oversized,
//! not-UTF-8 or wrongly shaped reply is a broken Gateway; those tests stay
//! the client's own.)

use std::future::Future;

use gateway_fakes::provider::{ProviderConfig, brave_result};
use gateway_fakes::rule::Rule;
use harness_gateway_client::{GatewayEndpoint, GatewaySearch, SecretString};
use plugin_web::{
    Freshness, SafeSearch, SearchError, SearchErrorKind, SearchProvider as _, SearchQuery,
    SearchResult, SearchResults,
};
use runvil::ErrorCode;
use serde_json::{Value, json};

use super::setup::{KEY, SEARCH_KEY, Setup, section};

/// The path the Gateway asks the fake for.
const SEARCH_PATH: &str = "/res/v1/web/search";

/// The most of an error body the client keeps, in bytes (its own limit).
const CLIENT_ERROR_BODY: usize = 2000;

/// Runs `future` to its end on a runtime of its own.
fn block_on<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

/// The real client, pointed at the test Gateway's API root with its key,
/// as a Host hands it `RUNVIL_GATEWAY_URL` and `RUNVIL_GATEWAY_API_KEY`.
fn client(setup: &Setup) -> GatewaySearch {
    let root = format!("http://127.0.0.1:{}/v1", setup.found.port);
    GatewaySearch::new(
        GatewayEndpoint::new(&root).unwrap(),
        SecretString::new(setup.found.api_key.clone()).unwrap(),
    )
}

/// One search through the real client.
fn search(setup: &Setup, query: SearchQuery) -> Result<SearchResults, SearchError> {
    block_on(client(setup).search(query))
}

/// A query for `text` with every option left out.
fn plain(text: &str) -> SearchQuery {
    SearchQuery {
        query: text.to_owned(),
        ..SearchQuery::default()
    }
}

/// A result row with only the link and its host, as the Gateway gives a
/// result the fake sent with only a `url`.
fn row(url: &str, site: &str) -> SearchResult {
    SearchResult {
        url: url.to_owned(),
        site_name: Some(site.to_owned()),
        ..SearchResult::default()
    }
}

/// Checks `error` is the client's backend error for the Gateway's answer
/// `status` with `body`, with the Gateway's error as its cause, and that
/// it never holds the search provider's key.
fn assert_backend(error: &SearchError, status: u16, body: &str) {
    assert_eq!(error.kind(), SearchErrorKind::Backend, "{error}");
    assert_eq!(
        error.to_string(),
        format!("backend returned {status}: {body}")
    );
    let cause = std::error::Error::source(error).unwrap();
    let cause = cause.downcast_ref::<runvil::Error>().unwrap();
    assert_eq!(cause.code, ErrorCode::ToolBackend);
    assert!(!error.to_string().contains(SEARCH_KEY), "{error}");
}

/// The same request sent raw with the Gateway's key: the body the client
/// should have been given.
fn raw_body(setup: &Setup, body: &Value) -> (u16, String) {
    let answer = setup.search_keyed(body);
    (answer.status, answer.text())
}

#[test]
fn c17_1_c6_1_r31_gatewaysearch_with_every_option_gets_the_cleaned_results() {
    let results = vec![
        json!({"url": "https://news.example/a?utm_source=feed&id=1"}),
        json!({"url": "https://old.news.example/x"}),
        json!({"url": "https://live.news.example/b"}),
        json!({"url": "https://other.example/c"}),
        json!({"url": "https://news.example/d"}),
        json!({"url": "https://news.example/e"}),
        json!({"url": "https://live.news.example/f"}),
    ];
    let setup = Setup::new("c17_1_c6_1_every_option", results, &section(""));
    let found = search(
        &setup,
        SearchQuery {
            count: Some(3),
            freshness: Some(Freshness::Pw),
            country: Some("DE".to_owned()),
            search_lang: Some("de".to_owned()),
            safesearch: Some(SafeSearch::Strict),
            include_domains: vec!["news.example".to_owned()],
            exclude_domains: vec!["old.news.example".to_owned()],
            ..plain("  rust news  ")
        },
    )
    .unwrap();
    // Trimmed; tracking removed; the excluded subdomain, the site not
    // included and a third row from one site dropped; cut to `count`.
    assert_eq!(found.query, "rust news");
    assert_eq!(
        found.results,
        [
            row("https://news.example/a?id=1", "news.example"),
            row("https://live.news.example/b", "live.news.example"),
            row("https://news.example/d", "news.example"),
        ]
    );
    let sent = setup.sent();
    assert_eq!(sent.len(), 1, "asked once");
    assert_eq!(
        sent[0].target,
        format!(
            "{SEARCH_PATH}?q=rust+news&count=9&freshness=pw&safesearch=strict&country=DE&search_lang=de&extra_snippets=true"
        )
    );
    // The provider's key goes only to the provider; the Gateway's key,
    // which the client sent, does not.
    assert_eq!(sent[0].header("x-subscription-token"), Some(SEARCH_KEY));
    assert!(sent[0].header("authorization").is_none());
    assert!(!sent[0].headers.values().any(|value| value.contains(KEY)));
    setup.finish();
}

#[test]
fn c17_1_c6_1_r31_gatewaysearch_with_no_options_gets_the_gateway_s_defaults() {
    let results = vec![
        json!({"url": "https://e.example/"}),
        json!({"url": "https://f.example/page"}),
    ];
    let setup = Setup::new(
        "c17_1_c6_1_no_options",
        results,
        &section("default_freshness = \"pm\"\ndefault_safesearch = \"off\"\n"),
    );
    let found = search(&setup, plain("hi")).unwrap();
    assert_eq!(
        found,
        SearchResults {
            query: "hi".to_owned(),
            results: vec![
                row("https://e.example/", "e.example"),
                row("https://f.example/page", "f.example"),
            ],
        }
    );
    // The client left every option out; the Gateway's defaults went to the
    // provider (10 wanted, so 20 asked for, S-23.9 step 2).
    let sent = setup.sent();
    assert_eq!(
        sent[0].target,
        format!("{SEARCH_PATH}?q=hi&count=20&freshness=pm&safesearch=off&extra_snippets=true")
    );
    setup.finish();
}

#[test]
fn c17_1_c6_1_s23_9_gatewaysearch_gets_titles_descriptions_snippets_age_and_site_name_cleaned() {
    // Milestones 16.38 and 19.15: the fake sends Brave's named fields with
    // markup, references and extra spaces; the client gets them cleaned.
    // Brave's `age` and `profile.name` come through; with no
    // `profile.name`, `site_name` is the link's host (decision 495).
    let mut first = brave_result(
        "https://news.example/a",
        "  <b>Rust</b> &amp;\n you ",
        "The <strong>Rust</strong> language &#39;24&hellip;",
        &["<i>first</i>", "second &lt;3"],
    );
    first["age"] = json!(" 3 <i>hours</i> ago ");
    first["profile"] = json!({"name": "News &amp; Co"});
    let results = vec![
        first,
        brave_result("https://b.example/", &"T".repeat(600), "", &[]),
    ];
    let setup = Setup::new("c17_1_c6_1_cleaned_text", results, &section(""));
    let found = search(&setup, plain("rust")).unwrap();
    assert_eq!(
        found.results,
        [
            SearchResult {
                title: "Rust & you".to_owned(),
                description: "The Rust language '24\u{2026}".to_owned(),
                age: Some("3 hours ago".to_owned()),
                extra_snippets: vec!["first".to_owned(), "second <3".to_owned()],
                ..row("https://news.example/a", "News & Co")
            },
            SearchResult {
                title: "T".repeat(512),
                ..row("https://b.example/", "b.example")
            },
        ]
    );
    setup.finish();
}

#[test]
fn c17_1_c6_2_a_blank_query_is_the_client_s_backend_error_400() {
    let setup = Setup::new("c17_1_c6_2_blank_query", Vec::new(), &section(""));
    let error = search(&setup, plain("   ")).unwrap_err();
    let (status, body) = raw_body(&setup, &json!({"query": "   "}));
    assert_eq!(status, 400);
    assert!(body.contains("\"malformed_request\""), "{body}");
    assert!(body.contains("web_search: "), "{body}");
    assert_backend(&error, 400, &body);
    assert!(setup.sent().is_empty(), "the provider was asked");
    setup.finish();
}

#[test]
fn c17_1_c6_2_c11_2_not_set_up_404_and_no_key_503_are_the_client_s_backend_errors() {
    let rows = [
        ("c17_1_c6_2_not_set_up_404", String::new(), 404, "not_found"),
        (
            "c17_1_c6_2_no_key_503",
            "\n[tools.web_search]\nprovider = \"brave\"\nbase_url = \"{fake}\"\n".to_owned(),
            503,
            "upstream_unavailable",
        ),
    ];
    for (test, settings, status, code) in rows {
        let setup = Setup::new(test, Vec::new(), &settings);
        let error = search(&setup, plain("rust")).unwrap_err();
        let (seen, body) = raw_body(&setup, &json!({"query": "rust"}));
        assert_eq!(seen, status, "{body}");
        assert!(body.contains(&format!("\"{code}\"")), "{body}");
        assert_backend(&error, status, &body);
        assert!(setup.sent().is_empty());
        setup.finish();
    }
}

#[test]
fn c17_1_s4_18_c11_2_the_provider_s_errors_are_the_client_s_backend_errors() {
    let errors = [
        (
            429,
            r#"{"error": {"message": "rate limit for this plan"}}"#.to_owned(),
        ),
        (500, format!("down\nfor now {SEARCH_KEY}")),
    ];
    let mut rules: Vec<Rule> = Vec::new();
    for (status, body) in &errors {
        // Once for the client, once for the raw request that compares.
        rules.push(Rule::new(SEARCH_PATH, *status, body).times(2));
    }
    let config = ProviderConfig {
        rules,
        ..ProviderConfig::default()
    };
    let setup = Setup::with("c17_1_s4_18_provider_errors", &config, &section(""));
    for (status, _) in &errors {
        let error = search(&setup, plain("rust")).unwrap_err();
        let (seen, body) = raw_body(&setup, &json!({"query": "rust"}));
        assert_eq!(seen, *status, "{body}");
        assert_backend(&error, *status, &body);
    }
    // A long message (the Gateway's 4,096 characters) is cut by the client
    // to its own limit, still a backend error with the status.
    setup.provide(&ProviderConfig {
        rules: vec![Rule::new(SEARCH_PATH, 400, &"x".repeat(5000))],
        ..ProviderConfig::default()
    });
    let error = search(&setup, plain("rust")).unwrap_err();
    assert_eq!(error.kind(), SearchErrorKind::Backend);
    let text = error.to_string();
    assert!(
        text.starts_with("backend returned 400: {\"error\":"),
        "{text}"
    );
    assert!(text.len() < CLIENT_ERROR_BODY + 128, "{}", text.len());
    setup.finish();
}

#[test]
fn c17_1_s23_9_c11_2_a_provider_that_cannot_be_reached_is_the_client_s_backend_error_502() {
    // Nothing listens on port 9 here.
    let setup = Setup::new(
        "c17_1_s23_9_cannot_be_reached",
        Vec::new(),
        &section("").replace("{fake}", "http://127.0.0.1:9/res/v1"),
    );
    let error = search(&setup, plain("rust")).unwrap_err();
    let (status, body) = raw_body(&setup, &json!({"query": "rust"}));
    assert_eq!(status, 502);
    assert!(body.contains("\"upstream_transport\""), "{body}");
    assert_backend(&error, 502, &body);
    setup.finish();
}
