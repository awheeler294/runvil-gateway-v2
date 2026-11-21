//! A streamed chat whose model server is slow to answer gets its stream at
//! once, with keep-alives (S-8.2), checked from outside with the fake
//! llama-server holding its headers.

use std::time::{Duration, Instant};

use gateway_conformance::http::{post, send_post};
use gateway_fakes::llama::{self, BackendError, Hold, Reply};
use serde_json::json;

use super::chat::{blocks, chat, data, open, ready_model};
use super::tests::finish;

/// One second between keep-alives.
const FAST: &str = "[timeouts]\nkeepalive_seconds = 1\n";

/// Ten seconds between keep-alives: the fake answers well inside them.
const QUICK: &str = "[timeouts]\nkeepalive_seconds = 10\n";

/// How long one read may wait.
const READ: Duration = Duration::from_secs(10);

/// Releases the fake's held replies after `after`, on a thread of its own.
fn release_after(state: &std::path::Path, after: Duration) -> std::thread::JoinHandle<()> {
    let state = state.to_path_buf();
    std::thread::spawn(move || {
        std::thread::sleep(after);
        llama::release(&state).unwrap();
    })
}

#[test]
fn s8_2_a_streamed_chat_whose_model_server_holds_its_headers_gets_its_stream_at_once() {
    let reply = Reply {
        hold: Some(Hold::BeforeHeaders),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("s8_2_holds_its_headers", reply, FAST);
    let started = Instant::now();
    let mut stream = open(&found, &chat(&json!({})));
    // The head came while the fake still holds its own (it is released
    // only below).
    let head = stream.head().clone();
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    assert_eq!(head.header("cache-control"), Some("no-cache"));
    assert_eq!(head.header("x-accel-buffering"), Some("no"));
    for _ in 0..3 {
        assert_eq!(
            stream.next_block(READ).unwrap().as_deref(),
            Some(": keep-alive")
        );
    }
    assert!(
        started.elapsed() >= Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    llama::release(&setup.state).unwrap();
    let rest = blocks(&mut stream);
    let events: Vec<&String> = rest
        .iter()
        .filter(|block| *block != ": keep-alive")
        .collect();
    assert!(
        events.iter().all(|block| block.starts_with("data: ")),
        "{rest:?}"
    );
    assert_eq!(
        events.last().map(|block| block.as_str()),
        Some("data: [DONE]")
    );
    assert_eq!(data(events[0])["choices"][0]["delta"]["role"], "assistant");
    finish(setup, gateway);
}

#[test]
fn s8_2_c4_3_an_error_after_the_early_stream_started_is_one_event_then_done() {
    let reply = Reply {
        hold: Some(Hold::BeforeHeaders),
        error: Some(BackendError::new(
            400,
            "exceed_context_size_error",
            "the request exceeds the available context size",
        )),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("s8_2_held_then_error", reply, FAST);
    let release = release_after(&setup.state, Duration::from_millis(2500));
    let mut stream = open(&found, &chat(&json!({})));
    assert_eq!(stream.head().status, 200);
    let all = blocks(&mut stream);
    release.join().unwrap();
    let events: Vec<&String> = all
        .iter()
        .filter(|block| *block != ": keep-alive")
        .collect();
    assert!(all.len() > events.len(), "no keep-alive: {all:?}");
    assert_eq!(events.len(), 2, "{all:?}");
    assert_eq!(
        data(events[0]),
        json!({"error": {
            "message": "the request exceeds the available context size",
            "type": "invalid_request_error",
            "code": "upstream_client_error",
        }})
    );
    assert_eq!(events[1], "data: [DONE]");
    finish(setup, gateway);
}

#[test]
fn s8_2_a_reply_within_the_interval_goes_out_with_its_own_status_and_headers() {
    let reply = Reply {
        error: Some(BackendError::new(429, "rate_limit", "quota spent")),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("s8_2_a_quick_reply", reply, QUICK);
    let mut stream = open(&found, &chat(&json!({})));
    let head = stream.head().clone();
    assert!(blocks(&mut stream).is_empty());
    assert_eq!(head.status, 429);
    assert_eq!(head.header("content-type"), Some("application/json"));
    let envelope: serde_json::Value = serde_json::from_slice(&head.body).unwrap();
    assert_eq!(envelope["error"]["code"], "upstream_rate_limited");
    finish(setup, gateway);
}

#[test]
fn s8_2_a_quick_stream_starts_with_its_first_event() {
    let (setup, gateway, found) = ready_model("s8_2_a_quick_stream", Reply::default(), QUICK);
    let mut stream = open(&found, &chat(&json!({})));
    assert_eq!(stream.head().status, 200);
    let all = blocks(&mut stream);
    assert!(all[0].starts_with("data: {"), "{all:?}");
    assert_eq!(all.last().map(String::as_str), Some("data: [DONE]"));
    finish(setup, gateway);
}

#[test]
fn s8_2_a_plain_chat_is_never_turned_into_a_stream() {
    let reply = Reply {
        hold: Some(Hold::BeforeHeaders),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("s8_2_a_plain_chat_waits", reply, FAST);
    let release = release_after(&setup.state, Duration::from_millis(2500));
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &chat(&json!({"stream": false})),
    )
    .unwrap();
    release.join().unwrap();
    assert_eq!(answer.status, 200);
    assert_eq!(answer.json().unwrap()["object"], "chat.completion");
    finish(setup, gateway);
}

/// How long the Gateway gives a client to send a request's headers
/// (OVERNIGHT-DECISIONS.md 62).
const HEAD_LIMIT: Duration = Duration::from_secs(120);

/// A slow test (over two minutes, the real limit): nextest gives it more
/// time (.config/nextest.toml).
#[test]
fn a_plain_chat_quiet_longer_than_the_head_limit_gets_its_whole_answer() {
    let reply = Reply {
        hold: Some(Hold::BeforeHeaders),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("a_plain_chat_quiet_longer", reply, QUICK);
    let quiet = HEAD_LIMIT + Duration::from_secs(5);
    let release = release_after(&setup.state, quiet);
    let started = Instant::now();
    let mut connection = send_post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &chat(&json!({"stream": false})),
    )
    .unwrap();
    connection
        .set_read_timeout(quiet + Duration::from_secs(30))
        .unwrap();
    let answer = connection.read_response().unwrap();
    release.join().unwrap();
    assert!(started.elapsed() >= quiet, "{:?}", started.elapsed());
    assert_eq!(answer.status, 200, "{}", answer.text());
    let completion = answer.json().unwrap();
    assert_eq!(completion["object"], "chat.completion");
    assert_eq!(completion["choices"][0]["message"]["role"], "assistant");
    finish(setup, gateway);
}
