//! Chat errors before and during a stream (C-4.3, C-4.4, C-11.2, C-11.3,
//! S-4.18, S-8.7, S-8.8, S-10.3), checked from outside with the fake
//! llama-server.

use gateway_conformance::http::post;
use gateway_fakes::llama::{self, BackendError, Control, Reply, Start, StreamError};
use serde_json::{Value, json};

use super::chat::{blocks, chat, data, open, ready_model};
use super::tests::{NAME, finish, launch, setup, wait_for_list, wait_for_runs};

/// The status, `Retry-After` and envelope of a chat answered before any
/// stream, for `body` (streamed or not, the answer is the same: C-4.3).
fn refused(
    found: &gateway_conformance::discovery::Discovery,
    body: &str,
) -> (u16, Option<String>, Value) {
    let mut stream = open(found, body);
    let head = stream.head().clone();
    assert!(blocks(&mut stream).is_empty());
    assert_eq!(
        head.header("content-type"),
        Some("application/json"),
        "{body}"
    );
    let envelope = serde_json::from_slice(&head.body).unwrap();
    (
        head.status,
        head.header("retry-after").map(str::to_owned),
        envelope,
    )
}

#[test]
fn c4_3_c4_4_s4_18_c11_2_the_model_servers_own_errors_keep_their_status_and_message() {
    // Old bug https://github.com/cppalliance/runvil/issues/64 (streamed
    // chats): the model server's own status and message are passed on.
    let error = |status, kind, message| Start {
        reply: Reply {
            error: Some(BackendError::new(status, kind, message)),
            ..Reply::default()
        },
        ..Start::default()
    };
    let crashes = Start {
        reply: Reply {
            crash_after_chunks: Some(0),
            ..Reply::default()
        },
        ..Start::default()
    };
    let control = Control {
        starts: vec![
            error(
                400,
                "exceed_context_size_error",
                "the request exceeds the available context size",
            ),
            error(429, "rate_limit", "quota spent"),
            error(500, "server_error", "Internal error\nwith two lines"),
            error(503, "unavailable_error", "server overloaded"),
            crashes,
        ],
        ..Control::default()
    };
    let names = ["m400", "m429", "m500", "m503", "crash"];
    let models: Vec<(&str, &str)> = names.iter().map(|name| (*name, "")).collect();
    let setup = setup("the_model_servers_own_errors", &control, &models, "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &names);
    let expected = [
        (
            400,
            "invalid_request_error",
            "upstream_client_error",
            "the request exceeds the available context size",
        ),
        (
            429,
            "rate_limit_error",
            "upstream_rate_limited",
            "quota spent",
        ),
        (
            500,
            "server_error",
            "upstream_error",
            "Internal error with two lines",
        ),
        (503, "server_error", "upstream_error", "server overloaded"),
    ];
    for (name, (status, kind, code, message)) in names.iter().zip(expected) {
        // Streamed, it is still a plain JSON answer, never a 200 stream.
        let (got, retry, envelope) = refused(&found, &chat(&json!({"model": name})));
        assert_eq!(got, status, "{name}");
        assert_eq!(retry, None, "{name}");
        assert_eq!(
            envelope,
            json!({"error": {"message": message, "type": kind, "code": code}}),
            "{name}"
        );
    }
    // A model server that breaks off before it answers: 502.
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &chat(&json!({"model": "crash", "stream": false})),
    )
    .unwrap();
    assert_eq!(answer.status, 502);
    let envelope = answer.json().unwrap();
    assert_eq!(envelope["error"]["type"], "server_error");
    assert_eq!(envelope["error"]["code"], "upstream_transport");
    let message = envelope["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("could not reach llama-server for model crash: "),
        "{message}"
    );
    finish(setup, gateway);
}

#[test]
fn s4_18_c4_4_a_plain_chat_gets_the_model_servers_own_status_and_message_whatever_its_body() {
    // Old bug https://github.com/cppalliance/runvil/issues/64
    // (ISSUES-SURVEY.md): a model server's refusal came
    // back only as "returned 400", without its own explanation. Here plain
    // (not streamed) chats, a 403, a body without `error.message`, and a
    // long message over several lines.
    let long: String = "abc\n".repeat(1500);
    let with = |status, error: Value| Start {
        reply: Reply {
            error: Some(BackendError { status, error }),
            ..Reply::default()
        },
        ..Start::default()
    };
    let control = Control {
        starts: vec![
            with(
                400,
                json!({"code": 400, "message": "the request exceeds the available context size", "type": "exceed_context_size_error"}),
            ),
            with(
                403,
                json!({"code": 403, "message": "Invalid API Key", "type": "authentication_error"}),
            ),
            with(422, json!("just text")),
            with(
                500,
                json!({"code": 500, "message": long, "type": "server_error"}),
            ),
        ],
        ..Control::default()
    };
    let names = ["m400", "m403", "m422", "m500"];
    let models: Vec<(&str, &str)> = names.iter().map(|name| (*name, "")).collect();
    let setup = setup("plain_model_server_errors", &control, &models, "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &names);
    let cut: String = "abc ".repeat(1500).chars().take(4096).collect();
    let expected = [
        (
            400,
            "invalid_request_error",
            "upstream_client_error",
            "the request exceeds the available context size",
        ),
        (
            403,
            "authentication_error",
            "upstream_client_error",
            "Invalid API Key",
        ),
        (
            422,
            "invalid_request_error",
            "upstream_client_error",
            "{\"error\":\"just text\"}",
        ),
        (500, "server_error", "upstream_error", cut.as_str()),
    ];
    for (name, (status, kind, code, message)) in names.iter().zip(expected) {
        let answer = post(
            found.port,
            "/v1/chat/completions",
            &[&found.bearer()],
            &chat(&json!({"model": name, "stream": false})),
        )
        .unwrap();
        assert_eq!(answer.status, status, "{name}: {}", answer.text());
        assert_eq!(
            answer.header("content-type"),
            Some("application/json"),
            "{name}"
        );
        assert_eq!(
            answer.json().unwrap(),
            json!({"error": {"message": message, "type": kind, "code": code}}),
            "{name}"
        );
    }
    finish(setup, gateway);
}

#[test]
fn c4_3_s8_8_the_model_servers_error_event_reaches_the_caller_in_the_contracts_shape() {
    let reply = Reply {
        stream_error: Some(StreamError {
            after_chunks: 2,
            error: json!({
                "code": 400, "message": "the request exceeds the available context size",
                "type": "exceed_context_size_error", "n_prompt_tokens": 5000, "n_ctx": 4096,
            }),
        }),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("the_model_servers_error_event", reply, "");
    let blocks = blocks(&mut open(&found, &chat(&json!({}))));
    assert_eq!(blocks.len(), 3, "{blocks:?}");
    let error = data(&blocks[2]);
    assert_eq!(
        error,
        json!({"error": {
            "code": "upstream_client_error",
            "message": "the request exceeds the available context size",
            "type": "invalid_request_error", "n_prompt_tokens": 5000, "n_ctx": 4096,
        }})
    );
    finish(setup, gateway);
}

#[test]
fn c4_3_s8_7_a_model_server_that_breaks_off_mid_stream_ends_it_with_one_error_event() {
    let reply = Reply {
        crash_after_chunks: Some(2),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("breaks_off_mid_stream", reply, "");
    let blocks = blocks(&mut open(&found, &chat(&json!({}))));
    assert_eq!(blocks.len(), 3, "{blocks:?}");
    assert!(blocks[1].starts_with("data: {\"choices\"") || blocks[1].starts_with("data: {"));
    let error = data(&blocks[2]);
    assert_eq!(error["error"]["type"], "server_error");
    assert_eq!(error["error"]["code"], "upstream_transport");
    let message = error["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with(&format!("could not reach llama-server for model {NAME}: ")),
        "{message}"
    );
    finish(setup, gateway);
}

#[test]
fn s8_7_a_stream_ending_without_done_ends_with_the_transport_error_event() {
    let reply = Reply {
        end_without_done: true,
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("ending_without_done", reply, "");
    let blocks = blocks(&mut open(&found, &chat(&json!({}))));
    assert!(
        !blocks.iter().any(|block| block == "data: [DONE]"),
        "{blocks:?}"
    );
    let error = data(blocks.last().unwrap());
    assert_eq!(
        error,
        json!({"error": {
            "message": format!("could not reach llama-server for model {NAME}: its reply ended without data: [DONE]"),
            "type": "server_error", "code": "upstream_transport",
        }})
    );
    finish(setup, gateway);
}

#[test]
fn c11_3_s10_3_c11_2_requests_refused_before_the_model_server() {
    let control = Control::every_start(Start {
        load_until_released: true,
        ..Start::default()
    });
    let setup = setup(
        "refused_before_the_model_server",
        &control,
        &[(NAME, "")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_runs(&setup, 1);
    // A model still starting: 503 model_loading, Retry-After 5, no stream.
    let (status, retry, envelope) = refused(&found, &chat(&json!({})));
    assert_eq!((status, retry.as_deref()), (503, Some("5")));
    assert_eq!(
        envelope,
        json!({"error": {"message": format!("model is loading: {NAME}"), "type": "server_error", "code": "model_loading"}})
    );
    // An unknown model, a wrong body: 404 and 400. (Another letter case of
    // the model's name is no longer unknown with the key: S-9.13.)
    let cases = [
        (
            chat(&json!({"model": "NOTHING:HERE"})),
            404,
            "model_not_found",
            "The model `NOTHING:HERE` does not exist.",
        ),
        ("not json".to_owned(), 400, "malformed_request", ""),
        (
            "[1, 2]".to_owned(),
            400,
            "malformed_request",
            "request body must be a JSON object",
        ),
        (
            chat(&json!({"model": 7})),
            400,
            "malformed_request",
            "`model` must be a string",
        ),
    ];
    for (body, status, code, message) in cases {
        let (got, _, envelope) = refused(&found, &body);
        assert_eq!(got, status, "{body}");
        assert_eq!(envelope["error"]["code"], code, "{body}");
        assert_eq!(envelope["error"]["type"], "invalid_request_error", "{body}");
        let said = envelope["error"]["message"].as_str().unwrap();
        if message.is_empty() {
            assert!(
                said.starts_with("request body is not valid JSON: "),
                "{said}"
            );
        } else {
            assert_eq!(said, message);
        }
    }
    // Nothing reached the model server, and once ready it answers.
    assert!(super::chat::chats(&setup).is_empty());
    llama::release_load(&setup.state).unwrap();
    wait_for_list(&found, &[NAME]);
    let blocks = blocks(&mut open(&found, &chat(&json!({}))));
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    finish(setup, gateway);
}

#[test]
fn c11_3_s1_2_s10_3_a_start_up_model_waiting_its_turn_answers_model_loading() {
    let control = Control {
        starts: vec![
            Start {
                load_until_released: true,
                ..Start::default()
            },
            Start::default(),
        ],
        ..Control::default()
    };
    let setup = setup(
        "a_start_up_model_waiting_its_turn",
        &control,
        &[("first", ""), ("second", "")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_runs(&setup, 1);
    for name in ["first", "second"] {
        let (status, retry, envelope) = refused(&found, &chat(&json!({"model": name})));
        assert_eq!((status, retry.as_deref()), (503, Some("5")), "{name}");
        assert_eq!(
            envelope,
            json!({"error": {"message": format!("model is loading: {name}"), "type": "server_error", "code": "model_loading"}})
        );
    }
    llama::release_load(&setup.state).unwrap();
    wait_for_list(&found, &["first", "second"]);
    finish(setup, gateway);
}

#[test]
fn s10_3_a_start_up_model_whose_load_failed_answers_model_not_loaded() {
    let control = Control::every_start(Start {
        crash_at_start: Some(4),
        ..Start::default()
    });
    let setup = setup("a_failed_start_up_model", &control, &[(NAME, "")], "");
    let (gateway, found) = launch(&setup);
    super::tests::wait_for_log(&setup.home, "llama-server exited during load");
    let (status, retry, envelope) = refused(&found, &chat(&json!({})));
    assert_eq!((status, retry.as_deref()), (503, Some("5")));
    assert_eq!(envelope["error"]["code"], "model_not_loaded");
    finish(setup, gateway);
}
