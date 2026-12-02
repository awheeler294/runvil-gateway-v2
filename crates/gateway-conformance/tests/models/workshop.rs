//! Workshop's own calls, replayed after milestone 8.1's checks (the
//! cross-site rules, JSON-only bodies, the header limit): the bearer key,
//! no `Sec-Fetch-*` or `Origin` headers, `Content-Type: application/json`
//! on every body and no `Content-Type` on a call without one, as Workshop's
//! gateway client sends them (its `forward` for the Settings page's calls
//! through `/gateway/api`, C-8.4; the Harness client for chat, C-4.1); the
//! progress stream as Workshop subscribes to it (C-7.4); and `POST
//! /shutdown` as Workshop's raw HTTP/1.0 request (C-3.7).

use std::fmt::Write as _;

use gateway_conformance::discovery::Discovery;
use gateway_conformance::events::EventStream;
use gateway_conformance::http::{RawResponse, exchange, post_shutdown, request};
use gateway_fakes::llama::Reply;
use serde_json::{Value, json};

use super::chat::{blocks, chat, data, open, ready_model};
use super::tests::{NAME, finish, get, wait_until};

/// One call as Workshop's `forward` makes it: the key, and
/// `Content-Type: application/json` exactly when there is a body.
fn forwarded(found: &Discovery, method: &str, path: &str, body: Option<&Value>) -> RawResponse {
    let port = found.port;
    let mut text = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\n",
        found.bearer()
    );
    match body {
        Some(body) => {
            let body = body.to_string();
            text.push_str("Content-Type: application/json\r\n");
            write!(text, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        }
        None => text.push_str("\r\n"),
    }
    exchange(port, &text).unwrap()
}

/// Checks `answer` passed the checks: neither refused for its credential
/// or its body's type, and a JSON answer.
fn passed(answer: &RawResponse, what: &str) -> Value {
    assert!(
        ![401, 403, 415].contains(&answer.status),
        "{what}: {} {}",
        answer.status,
        answer.text()
    );
    answer.json().unwrap()
}

#[test]
fn c4_1_c4_2_c5_1_c7_4_c3_7_workshops_own_calls_pass_the_security_checks() {
    let (setup, gateway, found) = ready_model("workshops_own_calls", Reply::default(), "");
    let bearer = found.bearer();
    // The model list and the status, as Workshop's client asks for them.
    for path in ["/v1/models", "/admin/status", "/admin/profiles"] {
        let answer = request(found.port, "GET", path, &[&bearer]).unwrap();
        assert_eq!(answer.status, 200, "{path}");
    }
    // The progress stream: its first event at once.
    let mut progress = EventStream::open(found.port, "/admin/progress", &[&bearer]).unwrap();
    assert_eq!(progress.head().status, 200);
    let first = progress
        .next_block(std::time::Duration::from_secs(10))
        .unwrap()
        .unwrap();
    assert!(data(&first)["busy"].is_boolean(), "{first}");
    drop(progress);
    // A streamed chat round with the Harness client's fields.
    let mut stream = open(
        &found,
        &chat(&json!({"stream_options": {"include_usage": true}})),
    );
    assert_eq!(stream.head().status, 200);
    let blocks = blocks(&mut stream);
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    // The Settings page's calls through Workshop's proxy.
    let model = json!({"model": NAME});
    for (method, path, body) in [
        ("POST", "/admin/unload-model", Some(&model)),
        ("POST", "/admin/load-model", Some(&model)),
        ("GET", &*format!("/admin/load-progress?model={NAME}"), None),
        ("GET", "/admin/system", None),
        ("GET", "/admin/library", None),
        ("GET", "/admin/downloads", None),
        ("DELETE", "/admin/downloads/999", None),
        (
            "POST",
            "/admin/downloads",
            Some(&json!({"source": "not a source"})),
        ),
        (
            "POST",
            "/admin/library/remove-preview",
            Some(&json!({"repo": "org/repo"})),
        ),
    ] {
        let answer = forwarded(&found, method, path, body);
        passed(&answer, &format!("{method} {path}"));
    }
    // A forwarded POST whose page call had no body: no Content-Type, so the
    // body's own check answers, not the type check.
    let answer = forwarded(&found, "POST", "/admin/unload-model", None);
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["error"]["code"], "malformed_request");
    // Workshop stops the Gateway with its raw HTTP/1.0 request.
    let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
    assert_eq!(answer.status, 202);
    let finished = gateway.wait(std::time::Duration::from_secs(30)).unwrap();
    assert!(finished.status.success(), "{}", finished.stdout);
    setup.home.remove().unwrap();
}

#[test]
fn s10_23_c7_4_once_a_model_has_loaded_the_progress_is_idle() {
    // Workshop's progress bar ran on after a load finished.
    let (setup, gateway, found) = ready_model("progress_idle_after_load", Reply::default(), "");
    let status = wait_until("the progress idle", || {
        let status = get(&found, "/admin/status");
        (status["progress"]["busy"] == json!(false)).then_some(status)
    });
    assert_eq!(status["progress"]["text"], json!(""), "{status}");
    finish(setup, gateway);
}
