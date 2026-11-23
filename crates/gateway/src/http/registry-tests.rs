use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;

use super::{Access, Found, Params, Route, Table, TableError, now};
use crate::http::Gate;
use crate::http::error::bare;

fn nothing(_: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    now(bare(StatusCode::NO_CONTENT))
}

/// Routes made for one test; they live as long as the test program.
fn routes(list: &[(&'static str, &'static str)]) -> &'static [Route] {
    let made: Vec<Route> = list
        .iter()
        .map(|&(method, pattern)| Route {
            method,
            pattern,
            access: Access::KeyOrCookie,
            handler: nothing,
            lists_problems: false,
            doc: super::operation::FOR_TESTS,
        })
        .collect();
    Vec::leak(made)
}

fn table(list: &[(&'static str, &'static str)]) -> Table {
    Table::build(routes(list), []).unwrap()
}

fn refusal(list: &[(&'static str, &'static str)]) -> String {
    Table::build(routes(list), []).unwrap_err().to_string()
}

fn params(found: Found) -> Vec<(&'static str, String)> {
    match found {
        Found::Route(_, Params(pieces)) => pieces,
        other => panic!("not found: {other:?}"),
    }
}

#[test]
fn r25_the_same_method_and_pattern_twice_is_refused_with_a_clear_message() {
    assert_eq!(
        refusal(&[("GET", "/health"), ("POST", "/health"), ("GET", "/health")]),
        "the route table cannot be built: the route GET /health is signed up twice"
    );
}

#[test]
fn r25_overlapping_patterns_for_one_method_are_refused() {
    for (a, b) in [
        ("/models/{name}", "/models/qwen"),
        ("/models/{name}", "/models/{other}"),
        ("/hf/{*rest}", "/hf/{owner}/{name}"),
        ("/hf/{*rest}", "/hf/a/{*more}"),
        ("/{*all}", "/health"),
        ("/config/{*rest}", "/config/x/"),
        ("/a/{x}/c", "/a/b/{y}"),
    ] {
        let message = refusal(&[("GET", a), ("GET", b)]);
        assert_eq!(
            message,
            format!(
                "the route table cannot be built: the routes GET {a} and GET {b} overlap: one request could reach both"
            )
        );
    }
}

#[test]
fn r25_patterns_that_no_one_path_matches_together_are_accepted() {
    for (a, b) in [
        ("/models/{name}", "/models"),
        ("/models/{name}", "/models/"),
        ("/models/{name}", "/models/{name}/readme"),
        ("/config/{*rest}", "/config"),
        ("/config/{*rest}", "/config/"),
        ("/a/{x}/c", "/a/b/d"),
        ("/health", "/Health"),
    ] {
        let built = Table::build(routes(&[("GET", a), ("GET", b)]), []);
        assert!(built.is_ok(), "{a} and {b}: {built:?}");
    }
    assert!(Table::build(routes(&[("GET", "/x/{a}"), ("POST", "/x/b")]), []).is_ok());
}

#[test]
fn r25_bad_patterns_and_methods_are_refused() {
    for (method, pattern, problem) in [
        (
            "GET",
            "health",
            "the pattern `health` does not start with `/`",
        ),
        (
            "GET",
            "/a/{*rest}/b",
            "the pattern `/a/{*rest}/b` has a `{*…}` segment that is not last",
        ),
        ("GET", "/a/{}", "the pattern `/a/{}` has a bad name"),
        ("GET", "/a/{*}", "the pattern `/a/{*}` has a bad name"),
        (
            "GET",
            "/a/b{c}",
            "the pattern `/a/b{c}` has `{` or `}` inside a segment",
        ),
        (
            "GET",
            "/a/{x}/{x}",
            "the pattern `/a/{x}/{x}` uses a name twice",
        ),
        (
            "get",
            "/a",
            "the route get /a has a method that is not upper-case letters",
        ),
    ] {
        assert_eq!(
            refusal(&[(method, pattern)]),
            format!("the route table cannot be built: {problem}")
        );
    }
    let error = Table::build(routes(&[]), [&["slots/{*}"][..]]).unwrap_err();
    assert_eq!(
        error,
        TableError(vec![
            "refused path: the pattern `slots/{*}` has a bad name".to_owned()
        ])
    );
}

#[test]
fn r25_every_problem_is_named() {
    let message = refusal(&[("GET", "/a"), ("GET", "/a"), ("GET", "b")]);
    assert_eq!(
        message,
        "the route table cannot be built: the route GET /a is signed up twice; the pattern `b` does not start with `/`"
    );
}

#[test]
fn r25_named_pieces_and_the_rest_match() {
    let table = table(&[
        ("GET", "/hf/model/{owner}/{name}/readme"),
        ("GET", "/config/{*rest}"),
        ("GET", "/config"),
        ("GET", "/config/"),
    ]);
    assert_eq!(
        params(table.find("GET", "/hf/model/Qwen/Qwen3-4B/readme")),
        [
            ("owner", "Qwen".to_owned()),
            ("name", "Qwen3-4B".to_owned())
        ]
    );
    assert_eq!(
        params(table.find("GET", "/config/icons/a.png")),
        [("rest", "icons/a.png".to_owned())]
    );
    assert_eq!(params(table.find("GET", "/config/")), []);
    assert_eq!(params(table.find("GET", "/config")), []);
    for path in [
        "/hf/model/Qwen//readme",
        "/hf/model/Qwen/Qwen3-4B",
        "/hf/model/Qwen/Qwen3-4B/readme/",
        "/hf/model/Qwen/a/b/readme",
        "/configs/x",
        "",
    ] {
        assert!(matches!(table.find("GET", path), Found::Missing), "{path}");
    }
}

#[test]
fn r25_a_path_served_with_other_methods_is_not_allowed_and_lists_them() {
    let table = table(&[
        ("POST", "/items/{id}"),
        ("DELETE", "/items/{id}"),
        ("GET", "/items/new"),
    ]);
    let Found::MethodNotAllowed(methods) = table.find("PUT", "/items/7") else {
        panic!("PUT /items/7 was not refused as a method");
    };
    assert_eq!(methods, ["DELETE", "POST"]);
    let Found::MethodNotAllowed(methods) = table.find("PUT", "/items/new") else {
        panic!("PUT /items/new was not refused as a method");
    };
    assert_eq!(methods, ["DELETE", "GET", "POST"]);
    assert!(matches!(table.find("GET", "/items/new"), Found::Route(..)));
    assert!(matches!(table.find("GET", "/items"), Found::Missing));
}

#[test]
fn r25_s4_16_refused_paths_are_not_found_unless_served_with_the_method() {
    let refused: &[&str] = &["health", "slots", "slots/{*rest}", "v1/health"];
    let table = Table::build(
        routes(&[
            ("GET", "/health"),
            ("GET", "/slots/{id}"),
            ("GET", "/other"),
        ]),
        [refused],
    )
    .unwrap();
    assert!(matches!(table.find("GET", "/health"), Found::Route(..)));
    assert!(matches!(table.find("GET", "/slots/3"), Found::Route(..)));
    for (method, path) in [
        ("POST", "/health"),
        ("POST", "/HEALTH/"),
        ("POST", "/slots/3"),
        ("GET", "/slots"),
        ("GET", "/V1/Health"),
    ] {
        assert!(
            matches!(table.find(method, path), Found::Missing),
            "{method} {path}"
        );
    }
    assert!(matches!(
        table.find("POST", "/other"),
        Found::MethodNotAllowed(_)
    ));
}
