//! Every serving route of S-4.2's table from outside, in one table: what
//! the model server receives (S-4.2), its own error answers passed on
//! with their status and message (S-4.18), and the Gateway's own failures'
//! statuses and codes (S-4.19); on the Anthropic routes in Anthropic's
//! shape (S-4.8).

use std::collections::BTreeMap;

use std::time::Duration;

use gateway_conformance::http::{RawResponse, send_post};
use gateway_fakes::llama::{BackendError, Control, Start};
use serde_json::Value;

use super::setup::Setup;

/// Each route of S-4.2's table: its method, path and a good body naming
/// `{model}`; whether its errors are Anthropic's.
const ROUTES: [(&str, &str, &str, bool); 8] = [
    (
        "POST",
        "/v1/chat/completions",
        r#"{"model": "{model}", "messages": [{"role": "user", "content": "Hi"}]}"#,
        false,
    ),
    (
        "POST",
        "/v1/completions",
        r#"{"model": "{model}", "prompt": "Hi"}"#,
        false,
    ),
    (
        "POST",
        "/v1/messages",
        r#"{"model": "{model}", "max_tokens": 8, "messages": [{"role": "user", "content": "Hi"}]}"#,
        true,
    ),
    (
        "POST",
        "/v1/messages/count_tokens",
        r#"{"model": "{model}", "messages": [{"role": "user", "content": "Hi"}]}"#,
        true,
    ),
    (
        "POST",
        "/v1/responses",
        r#"{"model": "{model}", "input": "Hi"}"#,
        false,
    ),
    (
        "POST",
        "/tokenize",
        r#"{"model": "{model}", "content": "Hi"}"#,
        false,
    ),
    (
        "POST",
        "/detokenize",
        r#"{"model": "{model}", "tokens": [72]}"#,
        false,
    ),
    ("GET", "/props?model={model}", "", false),
];

/// `route` asked of `setup` for `model`, with `headers`.
fn ask(
    setup: &Setup,
    (method, path, body): (&str, &str, &str),
    model: &str,
    headers: &[&str],
) -> RawResponse {
    let path = path.replace("{model}", model);
    if method == "GET" {
        return gateway_conformance::http::request(setup.found.port, "GET", &path, headers)
            .unwrap();
    }
    whole(setup, &path, headers, &body.replace("{model}", model))
}

/// `POST path` with `headers` and `body`, its body read whole whether
/// framed by `Content-Length` or chunked.
fn whole(setup: &Setup, path: &str, headers: &[&str], body: &str) -> RawResponse {
    let mut connection = send_post(setup.found.port, path, headers, body).unwrap();
    connection
        .set_read_timeout(Duration::from_secs(30))
        .unwrap();
    let mut answer = connection.read_head().unwrap();
    let chunked = answer
        .header("transfer-encoding")
        .is_some_and(|value| value.eq_ignore_ascii_case("chunked"));
    if chunked {
        while let Some(chunk) = connection.read_chunk().unwrap() {
            answer.body.extend(chunk);
        }
    } else {
        let length = answer
            .header("content-length")
            .map_or(0, |length| length.parse().unwrap());
        answer.body = connection.take(length).unwrap();
    }
    answer
}

/// The path a route reaches on the model server.
fn server_path(path: &str) -> &str {
    path.split('?').next().unwrap()
}

/// An error answer's status, type and code (the code empty in Anthropic's
/// shape, which has none) and message.
fn failure(answer: &RawResponse, anthropic: bool) -> (u16, String, String, String) {
    assert_eq!(answer.header("content-type"), Some("application/json"));
    let body = answer.json().unwrap();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    if anthropic {
        assert_eq!(body["type"], "error", "{body}");
        (
            answer.status,
            text(&body["error"]["type"]),
            String::new(),
            text(&body["error"]["message"]),
        )
    } else {
        (
            answer.status,
            text(&body["error"]["type"]),
            text(&body["error"]["code"]),
            text(&body["error"]["message"]),
        )
    }
}

#[test]
fn s4_2_each_route_reaches_the_same_path_with_only_the_model_server_s_headers() {
    let setup = Setup::new(
        "s4_2_each_route_reaches_the_same_path",
        &Control::default(),
        &["tiny"],
        "",
    );
    let key = setup.found.bearer();
    let headers = [
        key.as_str(),
        "X-Caller: mine",
        "Cookie: crumb=1",
        "anthropic-beta: tools",
    ];
    for (method, path, body, _) in ROUTES {
        let answer = ask(&setup, (method, path, body), "tiny", &headers);
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
        let received = setup.received(server_path(path));
        let last = received
            .last()
            .unwrap_or_else(|| panic!("{path} reached nothing"));
        assert_eq!(last.method, method, "{path}");
        assert_eq!(
            last.header("authorization"),
            Some(format!("Bearer {}", setup.server_key()).as_str()),
            "{path}"
        );
        for caller in ["x-caller", "cookie", "anthropic-beta", "x-api-key"] {
            assert!(last.header(caller).is_none(), "{path}: {caller}");
        }
        if method == "POST" {
            assert_eq!(
                last.header("content-type"),
                Some("application/json"),
                "{path}"
            );
            assert_eq!(last.json().unwrap()["model"], "tiny", "{path}");
        }
    }
    setup.finish();
}

#[test]
fn s4_18_s4_19_s4_8_the_model_server_s_own_errors_keep_their_status_on_every_route() {
    let long = "line one\nline two";
    let statuses: [(u16, &str, &str, &str, &str); 4] = [
        (
            400,
            "invalid_request_error",
            "upstream_client_error",
            "invalid_request_error",
            long,
        ),
        (
            403,
            "authentication_error",
            "upstream_client_error",
            "permission_error",
            "no entry",
        ),
        (
            429,
            "rate_limit_error",
            "upstream_rate_limited",
            "rate_limit_error",
            "busy",
        ),
        (500, "server_error", "upstream_error", "api_error", "broken"),
    ];
    let starts = statuses
        .iter()
        .map(|(status, _, _, _, message)| {
            let error = BackendError::new(*status, "some_error", message);
            // The Gateway reads `/props` itself while loading, so the
            // fake fails it only through its own switch (`props_error`).
            let errors: BTreeMap<String, BackendError> = ROUTES
                .iter()
                .filter(|(method, ..)| *method == "POST")
                .map(|(_, path, _, _)| (server_path(path).to_owned(), error.clone()))
                .collect();
            Start {
                errors,
                ..Start::default()
            }
        })
        .collect();
    let control = Control {
        starts,
        ..Control::default()
    };
    let names = ["e400", "e403", "e429", "e500"];
    let setup = Setup::new("s4_18_the_model_server_s_own_errors", &control, &names, "");
    let key = setup.found.bearer();
    for (name, (status, kind, code, anthropic_kind, message)) in names.iter().zip(statuses) {
        let message = message.replace('\n', " ");
        for (method, path, body, anthropic) in ROUTES {
            if method == "GET" {
                continue;
            }
            let answer = ask(&setup, (method, path, body), name, &[&key]);
            let expected = if anthropic {
                (
                    status,
                    anthropic_kind.to_owned(),
                    String::new(),
                    message.clone(),
                )
            } else {
                (status, kind.to_owned(), code.to_owned(), message.clone())
            };
            assert_eq!(failure(&answer, anthropic), expected, "{name} {path}");
        }
    }
    setup.finish();
}

#[test]
fn s4_19_s4_2_the_gateway_s_own_failures_have_their_status_and_code() {
    let setup = Setup::new(
        "s4_19_the_gateway_s_own_failures",
        &Control::default(),
        &["tiny"],
        "",
    );
    let key = setup.found.bearer();
    let cases = [
        (
            "{",
            400,
            "malformed_request",
            "request body is not valid JSON: ",
        ),
        (
            "[]",
            400,
            "malformed_request",
            "request body must be a JSON object",
        ),
        (
            r#"{"model": 1}"#,
            400,
            "malformed_request",
            "`model` must be a string",
        ),
        (
            r#"{"model": "nope"}"#,
            404,
            "model_not_found",
            "The model `nope` does not exist.",
        ),
    ];
    for (method, path, _, anthropic) in ROUTES {
        if method == "GET" {
            continue;
        }
        for (body, status, code, message) in cases {
            let answer = whole(&setup, path, &[&key], body);
            let (got_status, got_kind, got_code, got_message) = failure(&answer, anthropic);
            assert_eq!(got_status, status, "{path} {body}");
            if anthropic {
                let kind = if status == 404 {
                    "not_found_error"
                } else {
                    "invalid_request_error"
                };
                assert_eq!(got_kind, kind, "{path} {body}");
            } else {
                assert_eq!(
                    (got_kind.as_str(), got_code.as_str()),
                    ("invalid_request_error", code),
                    "{path} {body}"
                );
            }
            assert!(
                got_message.starts_with(message),
                "{path} {body}: {got_message}"
            );
        }
    }
    let answer = ask(&setup, ("GET", "/props?model={model}", ""), "nope", &[&key]);
    assert_eq!(failure(&answer, false).2, "model_not_found");
    setup.finish();
}
