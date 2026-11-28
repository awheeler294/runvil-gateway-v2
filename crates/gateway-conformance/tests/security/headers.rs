//! Security headers on every reply, from outside (S-3.20): one sample of
//! every kind of answer (a route's, a refusal, a bare 403, 404, 405, the
//! page and its files, the sign-in link's redirect and an event stream)
//! carries each of the four headers exactly once, the page's own (S-3.13)
//! not doubled; a streamed chat reply too. No reply carries an
//! `Access-Control-*` header for a website not on the allow-list, a
//! provider's own are never passed on, and `OPTIONS` answers 405 (S-3.12).

use std::time::Duration;

use gateway_conformance::events::EventStream;
use gateway_conformance::http::{PAGE_FILE_LIMIT, RawResponse, exchange, request_within};
use gateway_fakes::provider::ProviderConfig;
use gateway_fakes::rule::Rule;

use super::provider::{finish_with_provider, start_with_provider};
use super::tests::send;

/// The four headers of S-3.20 and their values.
const HEADERS: [(&str, &str); 4] = [
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "no-referrer"),
    ("x-frame-options", "DENY"),
    (
        "permissions-policy",
        "camera=(), microphone=(), geolocation=()",
    ),
];

/// A request (method, path, headers, body) and the status it gets.
type Sample<'a> = (&'a str, &'a str, Vec<&'a str>, Option<&'a str>, u16);

/// Asserts `answer` carries each of [`HEADERS`] exactly once.
fn protected(answer: &RawResponse, what: &str) {
    for (name, value) in HEADERS {
        let found: Vec<&str> = answer
            .headers
            .iter()
            .filter(|(found, _)| found == name)
            .map(|(_, value)| value.as_str())
            .collect();
        assert_eq!(found, [value], "{what}: {name} in {:?}", answer.headers);
    }
}

#[test]
fn s3_20_every_kind_of_answer_carries_the_security_headers_once() {
    let (home, gateway, found, provider) = start_with_provider(
        "s3_20_every_kind_of_answer_carries_the_headers",
        &ProviderConfig::default(),
    );
    let bearer = found.bearer();
    let auth = format!("/auth?key={}", found.api_key);
    let chat = r#"{"model": "no-such-model", "messages": [{"role": "user", "content": "hi"}]}"#;
    let samples: [Sample<'_>; 10] = [
        ("GET", "/health", vec![], None, 200),
        ("GET", "/v1/models", vec![bearer.as_str()], None, 200),
        ("GET", "/admin/status", vec![], None, 401),
        ("GET", "/nope", vec![], None, 404),
        ("DELETE", "/v1/models", vec![], None, 405),
        ("OPTIONS", "/v1/models", vec![], None, 405),
        (
            "GET",
            "/v1/models",
            vec![bearer.as_str(), "Origin: http://evil.example"],
            None,
            403,
        ),
        (
            "POST",
            "/v1/chat/completions",
            vec![bearer.as_str(), "Content-Type: application/json"],
            Some(chat),
            404,
        ),
        ("GET", "/admin/system", vec![bearer.as_str()], None, 200),
        ("GET", auth.as_str(), vec![], None, 302),
    ];
    for (method, path, headers, body, status) in samples {
        let answer = send(&found, method, path, &headers, body);
        assert_eq!(answer.status, status, "{method} {path}: {}", answer.text());
        protected(&answer, &format!("{method} {path}"));
    }
    // The page and one of its files, with the page's own headers.
    for path in ["/config/", "/config/app.js"] {
        let answer = request_within(found.port, "GET", path, &[], PAGE_FILE_LIMIT).unwrap();
        assert_eq!(answer.status, 200, "{path}");
        protected(&answer, path);
    }
    // A wrong Host: the bare 403 of C-1.5.
    let bare = exchange(
        found.port,
        "GET /health HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n",
    )
    .unwrap();
    assert_eq!(bare.status, 403);
    assert!(bare.body.is_empty());
    protected(&bare, "the wrong Host");
    // An event stream, which never ends by itself (C-7.4).
    let events = EventStream::open(found.port, "/admin/progress", &[&bearer]).unwrap();
    assert_eq!(events.head().status, 200);
    protected(events.head(), "the progress stream");
    drop(events);
    // A streamed chat reply, passed on as it arrives.
    let streamed = r#"{"model": "fake/chat", "stream": true, "messages": [{"role": "user", "content": "hi"}]}"#;
    let mut chat =
        EventStream::post(found.port, "/v1/chat/completions", &[&bearer], streamed).unwrap();
    assert_eq!(chat.head().status, 200);
    assert_eq!(
        chat.head().header("content-type"),
        Some("text/event-stream")
    );
    protected(chat.head(), "a streamed chat");
    let first = chat.next_block(Duration::from_secs(10)).unwrap().unwrap();
    assert!(first.contains("Hello."), "{first}");
    drop(chat);
    finish_with_provider(home, gateway, provider);
}

/// The `Access-Control-*` headers of `answer`.
fn cross_site(answer: &RawResponse) -> Vec<&(String, String)> {
    answer
        .headers
        .iter()
        .filter(|(name, _)| name.starts_with("access-control-"))
        .collect()
}

#[test]
fn s3_12_no_cross_site_headers_and_options_is_405_for_an_unlisted_website() {
    let (home, gateway, found, provider) = start_with_provider(
        "s3_12_no_cross_site_headers_and_options_is_405",
        &ProviderConfig::default(),
    );
    let bearer = found.bearer();
    let asking = [
        "Origin: http://evil.example",
        "Access-Control-Request-Method: POST",
        "Access-Control-Request-Headers: authorization",
    ];
    for path in [
        "/v1/models",
        "/v1/chat/completions",
        "/admin/status",
        "/admin/system",
    ] {
        for headers in [&[][..], &[bearer.as_str()][..], &asking[..]] {
            let answer = send(&found, "OPTIONS", path, headers, None);
            assert_eq!(answer.status, 405, "{path} {headers:?}: {}", answer.text());
            assert!(
                cross_site(&answer).is_empty(),
                "{path}: {:?}",
                answer.headers
            );
        }
    }
    for (method, path, headers) in [
        ("GET", "/v1/models", vec![bearer.as_str()]),
        ("GET", "/admin/status", vec![]),
        (
            "GET",
            "/v1/models",
            vec![bearer.as_str(), "Origin: http://evil.example"],
        ),
    ] {
        let answer = send(&found, method, path, &headers, None);
        assert!(
            cross_site(&answer).is_empty(),
            "{path}: {:?}",
            answer.headers
        );
    }
    finish_with_provider(home, gateway, provider);
}

#[test]
fn s3_12_a_provider_s_cross_site_headers_are_never_passed_on() {
    let reply = r#"{"id": "c1", "object": "chat.completion", "model": "real-model-1", "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}]}"#;
    let refused = r#"{"error": {"message": "no", "type": "invalid_request_error"}}"#;
    for (status, body) in [(200, reply), (400, refused)] {
        let rule = Rule::new("/v1/chat/completions", status, body)
            .header("Content-Type", "application/json")
            .header("Access-Control-Allow-Origin", "*")
            .header("Access-Control-Allow-Credentials", "true")
            .header("Access-Control-Expose-Headers", "x-secret");
        let config = ProviderConfig {
            rules: vec![rule],
            ..ProviderConfig::default()
        };
        let (home, gateway, found, provider) =
            start_with_provider("s3_12_a_provider_s_cross_site_headers", &config);
        let chat = r#"{"model": "fake/chat", "messages": [{"role": "user", "content": "hi"}]}"#;
        let answer = send(
            &found,
            "POST",
            "/v1/chat/completions",
            &[&found.bearer(), "Content-Type: application/json"],
            Some(chat),
        );
        assert_eq!(answer.status, status, "{}", answer.text());
        assert!(
            cross_site(&answer).is_empty(),
            "{status}: {:?}",
            answer.headers
        );
        finish_with_provider(home, gateway, provider);
    }
}
