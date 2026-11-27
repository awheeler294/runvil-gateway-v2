use axum::http::StatusCode;
use serde_json::{Value, json};

use super::*;

/// The links `answer` gives, in order.
fn links(answer: &Value) -> Vec<String> {
    read(answer.to_string().as_bytes())
        .unwrap()
        .into_iter()
        .map(|found| found.url)
        .collect()
}

/// The failure `body` gives.
fn failure(body: &[u8]) -> ApiError {
    match read(body) {
        Err(error) => error,
        Ok(found) => panic!("read: {found:?}"),
    }
}

#[test]
fn s23_9_the_answer_is_read_from_web_results() {
    let answer = json!({
        "type": "search",
        "web": {"results": [{"url": "https://a.com/1"}, {"url": "https://b.com/2"}]}
    });
    assert_eq!(links(&answer), ["https://a.com/1", "https://b.com/2"]);
}

#[test]
fn s23_9_no_web_or_no_results_means_no_results() {
    // Decision 493.
    for answer in [
        json!({}),
        json!({"web": {}}),
        json!({"web": null}),
        json!({"web": "x"}),
        json!({"web": {"results": null}}),
        json!({"web": {"results": {"url": "https://a.com"}}}),
    ] {
        assert_eq!(links(&answer), Vec::<String>::new(), "{answer}");
    }
}

#[test]
fn s23_9_a_bad_result_never_breaks_the_list() {
    // Decision 493: a result with no `url` text is dropped, the rest kept.
    let answer = json!({"web": {"results": [
        "text",
        null,
        7,
        [],
        {},
        {"url": null},
        {"url": 5},
        {"url": ["https://x.com"]},
        {"url": "https://kept.com/", "title": 5, "description": {}, "age": []},
    ]}});
    assert_eq!(links(&answer), ["https://kept.com/"]);
}

#[test]
fn s23_9_an_answer_that_is_not_json_is_upstream_protocol() {
    for body in [&b"<html>busy</html>"[..], b"", b"{\"web\":", b"\xff\xfe"] {
        let error = failure(body);
        assert_eq!(error.status(), StatusCode::BAD_GATEWAY);
        assert_eq!(error.code(), "upstream_protocol");
        let message = error.object()["message"].as_str().unwrap().to_owned();
        assert_eq!(message, "web_search: the answer is not the provider's JSON");
    }
}

#[test]
fn s23_9_json_that_is_not_an_object_is_upstream_protocol() {
    // Decision 493: only a JSON object is Brave's.
    for body in [
        "[]",
        "null",
        "\"web\"",
        "3",
        "[{\"url\":\"https://a.com\"}]",
    ] {
        let error = failure(body.as_bytes());
        assert_eq!(error.code(), "upstream_protocol", "{body}");
        assert_eq!(error.object()["type"], "server_error");
    }
}

#[test]
fn s23_9_the_title_description_and_extra_snippets_are_read_by_brave_s_names() {
    // Milestone 16.38: the names Brave's web search documentation page
    // (the one S-23.9 links) gives each item of `web.results`. The text is
    // read as given; step 4 cleans it.
    let answer = json!({"web": {"results": [{
        "title": "<b>Rust</b> &amp; you",
        "url": "https://a.com/",
        "description": "  The <strong>Rust</strong>\n language ",
        "extra_snippets": ["one", "two &lt;3"],
    }]}});
    let found = read(answer.to_string().as_bytes()).unwrap();
    assert_eq!(
        found,
        [Found {
            url: "https://a.com/".to_owned(),
            title: Some("<b>Rust</b> &amp; you".to_owned()),
            description: Some("  The <strong>Rust</strong>\n language ".to_owned()),
            extra_snippets: vec!["one".to_owned(), "two &lt;3".to_owned()],
            ..Found::default()
        }]
    );
}

#[test]
fn s23_9_age_and_brave_s_site_name_are_not_read_yet() {
    // The page S-23.9 links names no age field and no site name of
    // Brave's own (16.38); they are not guessed, so whatever the answer
    // holds they read as nothing and `site_name` becomes the link's host.
    let answer = json!({"web": {"results": [{
        "url": "https://a.com/",
        "age": "2 days ago",
        "page_age": "2026-11-24",
        "profile": {"name": "A"},
        "meta_url": {"hostname": "a.com"},
        "site_name": "A",
    }]}});
    let found = read(answer.to_string().as_bytes()).unwrap();
    assert_eq!(found, [Found::at("https://a.com/")]);
}

#[test]
fn s23_9_a_result_with_fields_that_are_not_text_is_kept_with_them_empty() {
    // The 16.26 review: a title, description, age, snippets or site name
    // that is not text never drops the result or breaks the reply.
    let answer = json!({"web": {"results": [{
        "url": "https://a.com/",
        "title": 5,
        "description": {"x": 1},
        "age": [],
        "extra_snippets": [1, null, "s"],
        "profile": "p",
        "meta_url": 3,
    }]}});
    let found = read(answer.to_string().as_bytes()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].url, "https://a.com/");
    assert_eq!(found[0].title, None);
    assert_eq!(found[0].description, None);
    assert_eq!(found[0].age, None);
    // Only the snippet items that are text are kept, in order.
    assert_eq!(found[0].extra_snippets, ["s"]);
    let answer = json!({"web": {"results": [{"url": "https://a.com/", "extra_snippets": "s"}]}});
    let found = read(answer.to_string().as_bytes()).unwrap();
    assert_eq!(found, [Found::at("https://a.com/")]);
}
