//! The first-word and stall time limits of a chat reply (S-8.5, S-8.6,
//! S-8.7), checked from outside with the fake llama-server holding its
//! headers, its first word or the rest of its reply, and short limits in
//! the settings.

use std::time::{Duration, Instant};

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{post, send_post};
use gateway_fakes::llama::{Hold, Reply};
use serde_json::{Value, json};

use super::chat::{blocks, chat, data, open, ready_model};
use super::tests::finish;

/// The Gateway's error event's data (S-8.7).
fn gateway_error(message: &str, code: &str) -> Value {
    json!({"error": {"message": message, "type": "server_error", "code": code}})
}

/// Sends a plain chat and reads its answer, which must be cut off: the
/// error the reading met.
fn cut_off_plain_chat(found: &Discovery) -> String {
    let mut connection = send_post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &chat(&json!({"stream": false})),
    )
    .unwrap();
    let error = connection.read_response().unwrap_err();
    error.to_string()
}

/// The blocks of `blocks` other than keep-alives.
fn events(blocks: &[String]) -> Vec<&String> {
    blocks
        .iter()
        .filter(|block| *block != ": keep-alive")
        .collect()
}

#[test]
fn s8_5_s8_2_a_streamed_chat_whose_headers_never_come_gets_the_early_streams_error_event() {
    let reply = Reply {
        hold: Some(Hold::BeforeHeaders),
        ..Reply::default()
    };
    let settings = "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 3\n";
    let (setup, gateway, found) = ready_model("s8_5_headers_never_come", reply, settings);
    let started = Instant::now();
    let mut stream = open(&found, &chat(&json!({})));
    assert_eq!(stream.head().status, 200);
    let all = blocks(&mut stream);
    let took = started.elapsed();
    assert!(took >= Duration::from_secs(3), "{took:?}");
    let events = events(&all);
    assert!(all.len() > events.len(), "no keep-alive: {all:?}");
    assert_eq!(events.len(), 2, "{all:?}");
    assert_eq!(
        data(events[0]),
        gateway_error("no reply within 3 s", "first_token_timeout")
    );
    assert_eq!(events[1], "data: [DONE]");
    finish(setup, gateway);
}

#[test]
fn s8_5_headers_too_late_before_any_stream_started_are_504_for_plain_and_streamed_chats() {
    let reply = Reply {
        hold: Some(Hold::BeforeHeaders),
        ..Reply::default()
    };
    // Keep-alives every 10 s: the limit runs out before an early stream.
    let settings = "[timeouts]\nkeepalive_seconds = 10\nfirst_token_seconds = 1\n";
    let (setup, gateway, found) = ready_model("s8_5_headers_too_late", reply, settings);
    for stream in [false, true] {
        let started = Instant::now();
        let answer = post(
            found.port,
            "/v1/chat/completions",
            &[&found.bearer()],
            &chat(&json!({"stream": stream})),
        )
        .unwrap();
        let took = started.elapsed();
        assert!(took >= Duration::from_secs(1), "{took:?}");
        assert!(took < Duration::from_secs(8), "{took:?}");
        assert_eq!(answer.status, 504, "{}", answer.text());
        assert_eq!(
            answer.json().unwrap(),
            gateway_error("no reply within 1 s", "first_token_timeout")
        );
    }
    finish(setup, gateway);
}

#[test]
fn s8_5_s8_7_a_stream_whose_first_word_never_follows_its_headers_ends_with_the_error_event() {
    let reply = Reply {
        hold: Some(Hold::AfterChunks(0)),
        ..Reply::default()
    };
    let settings = "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 2\n";
    let (setup, gateway, found) = ready_model("s8_5_first_word_never", reply, settings);
    let started = Instant::now();
    let mut stream = open(&found, &chat(&json!({})));
    assert_eq!(stream.head().status, 200);
    let all = blocks(&mut stream);
    assert!(started.elapsed() >= Duration::from_secs(2));
    let events = events(&all);
    // One event, and no [DONE] after it (S-8.7).
    assert_eq!(events.len(), 1, "{all:?}");
    assert_eq!(
        data(events[0]),
        gateway_error("no reply within 2 s", "first_token_timeout")
    );
    finish(setup, gateway);
}

#[test]
fn s8_6_s8_1_s8_7_a_stream_stalled_mid_reply_ends_though_keep_alives_go_on() {
    let reply = Reply {
        hold: Some(Hold::AfterChunks(3)),
        ..Reply::default()
    };
    let settings = "[timeouts]\nkeepalive_seconds = 1\nstream_stall_seconds = 3\n";
    let (setup, gateway, found) = ready_model("s8_6_stalled_mid_reply", reply, settings);
    let mut stream = open(&found, &chat(&json!({})));
    assert_eq!(stream.head().status, 200);
    let all = blocks(&mut stream);
    let events = events(&all);
    assert_eq!(events.len(), 4, "{all:?}");
    for event in &events[..3] {
        assert!(data(event)["choices"].is_array(), "{all:?}");
    }
    assert_eq!(
        data(events[3]),
        gateway_error("the reply stalled for 3 s", "stream_stall_timeout")
    );
    // Keep-alives were sent during the stall, and did not stop it.
    let stall: Vec<&String> = all.iter().skip_while(|block| *block != events[2]).collect();
    assert!(
        stall
            .iter()
            .filter(|block| **block == ": keep-alive")
            .count()
            >= 2,
        "{all:?}"
    );
    finish(setup, gateway);
}

#[test]
fn s8_5_s8_6_a_slow_but_steady_stream_is_never_cut() {
    let reply = Reply {
        content: "one two three four five six seven eight".to_owned(),
        chunk_delay_ms: 450,
        ..Reply::default()
    };
    let settings =
        "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 1\nstream_stall_seconds = 1\n";
    let (setup, gateway, found) = ready_model("s8_6_slow_but_steady", reply, settings);
    let started = Instant::now();
    let mut stream = open(&found, &chat(&json!({})));
    let all = blocks(&mut stream);
    // Far longer in all than either limit.
    assert!(started.elapsed() >= Duration::from_secs(4));
    assert!(
        !all.iter().any(|block| block.contains("\"error\"")),
        "{all:?}"
    );
    let text: String = all
        .iter()
        .filter(|block| block.starts_with("data: {"))
        .filter_map(|block| {
            data(block)["choices"][0]["delta"]["content"]
                .as_str()
                .map(str::to_owned)
        })
        .collect();
    assert_eq!(text, "one two three four five six seven eight");
    assert_eq!(all.last().map(String::as_str), Some("data: [DONE]"));
    finish(setup, gateway);
}

#[test]
fn s8_5_s8_6_c4_5_a_long_steady_thinking_phase_is_never_cut() {
    // Old bug https://github.com/cppalliance/runvil/issues/70
    // (ISSUES-SURVEY.md): a thinking model was cut off
    // after a fixed time although it was still working. Here it thinks far
    // longer than either limit, one word at a time, before its answer.
    let thought = "first second third fourth fifth sixth seventh eighth ninth tenth";
    let reply = Reply {
        reasoning: Some(thought.to_owned()),
        content: "Done thinking.".to_owned(),
        chunk_delay_ms: 450,
        ..Reply::default()
    };
    let settings =
        "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 1\nstream_stall_seconds = 1\n";
    let (setup, gateway, found) = ready_model("s8_6_long_steady_thinking", reply, settings);
    let started = Instant::now();
    let body = chat(&json!({"chat_template_kwargs": {"enable_thinking": true}}));
    let all = blocks(&mut open(&found, &body));
    assert!(started.elapsed() >= Duration::from_secs(5));
    assert!(
        !all.iter().any(|block| block.contains("\"error\"")),
        "{all:?}"
    );
    let joined = |field: &str| -> String {
        all.iter()
            .filter(|block| block.starts_with("data: {"))
            .filter_map(|block| {
                data(block)["choices"][0]["delta"][field]
                    .as_str()
                    .map(str::to_owned)
            })
            .collect()
    };
    assert_eq!(joined("reasoning_content"), thought);
    assert_eq!(joined("content"), "Done thinking.");
    assert_eq!(all.last().map(String::as_str), Some("data: [DONE]"));
    finish(setup, gateway);
}

#[test]
fn s8_5_s8_6_before_the_first_word_progress_and_comments_never_start_the_stall_limit() {
    // The owner's answer to OVERNIGHT-DECISIONS.md 64 b: reading a long
    // prompt counts under the first-word limit only. A comment and a
    // progress event 1.6 s apart, then the first word 1.6 s later, with a
    // 1 s stall limit.
    let progress = json!({"choices": [], "prompt_progress": {"processed": 10, "total": 99}});
    let reply = Reply {
        lead_in: vec![": processing".to_owned(), format!("data: {progress}")],
        lead_in_delay_ms: 1600,
        ..Reply::default()
    };
    let settings =
        "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 30\nstream_stall_seconds = 1\n";
    let (setup, gateway, found) = ready_model("s8_6_not_before_the_first_word", reply, settings);
    let started = Instant::now();
    let mut stream = open(&found, &chat(&json!({})));
    assert_eq!(stream.head().status, 200);
    let all = blocks(&mut stream);
    assert!(started.elapsed() >= Duration::from_millis(4800));
    assert!(
        !all.iter().any(|block| block.contains("\"error\"")),
        "{all:?}"
    );
    // The model server's comment and progress event are passed on.
    assert!(all.iter().any(|block| block == ": processing"), "{all:?}");
    assert!(
        all.iter().any(|block| block.contains("prompt_progress")),
        "{all:?}"
    );
    assert_eq!(all.last().map(String::as_str), Some("data: [DONE]"));
    finish(setup, gateway);
}

#[test]
fn s8_5_s8_7_a_model_servers_comment_is_not_the_first_word() {
    // The owner's answer to OVERNIGHT-DECISIONS.md 64 a.
    let reply = Reply {
        lead_in: vec![": processing".to_owned()],
        hold: Some(Hold::AfterChunks(1)),
        ..Reply::default()
    };
    let settings =
        "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 2\nstream_stall_seconds = 1\n";
    let (setup, gateway, found) = ready_model("s8_5_comment_not_first_word", reply, settings);
    let started = Instant::now();
    let mut stream = open(&found, &chat(&json!({})));
    assert_eq!(stream.head().status, 200);
    let all = blocks(&mut stream);
    assert!(started.elapsed() >= Duration::from_secs(2));
    let events = events(&all);
    assert_eq!(events.len(), 2, "{all:?}");
    assert_eq!(events[0], ": processing");
    assert_eq!(
        data(events[1]),
        gateway_error("no reply within 2 s", "first_token_timeout")
    );
    finish(setup, gateway);
}

#[test]
fn s8_5_s8_6_blank_lines_and_events_without_data_are_not_the_first_word() {
    // D-128, D-129: a blank line and events of `event:`, `id:` or `retry:`
    // lines alone, 1.3 s apart, then the first word 1.3 s later, with a
    // 1 s stall limit: never cut.
    let reply = Reply {
        lead_in: vec![
            String::new(),
            "event: ping".to_owned(),
            "id: 1\nretry: 500".to_owned(),
        ],
        lead_in_delay_ms: 1300,
        ..Reply::default()
    };
    let settings =
        "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 30\nstream_stall_seconds = 1\n";
    let (setup, gateway, found) = ready_model("s8_6_no_data_not_first_word", reply, settings);
    let started = Instant::now();
    let mut stream = open(&found, &chat(&json!({})));
    assert_eq!(stream.head().status, 200);
    let all = blocks(&mut stream);
    assert!(started.elapsed() >= Duration::from_millis(5000));
    assert!(
        !all.iter().any(|block| block.contains("\"error\"")),
        "{all:?}"
    );
    assert!(all.iter().any(|block| block == "event: ping"), "{all:?}");
    assert_eq!(all.last().map(String::as_str), Some("data: [DONE]"));
    finish(setup, gateway);
    // The same, then the model server goes quiet: the first-word limit ends
    // the reply, not the stall limit.
    let reply = Reply {
        lead_in: vec![String::new(), "event: ping".to_owned()],
        hold: Some(Hold::AfterChunks(2)),
        ..Reply::default()
    };
    let settings =
        "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 3\nstream_stall_seconds = 1\n";
    let (setup, gateway, found) = ready_model("s8_5_no_data_then_quiet", reply, settings);
    let started = Instant::now();
    let mut stream = open(&found, &chat(&json!({})));
    assert_eq!(stream.head().status, 200);
    let all = blocks(&mut stream);
    assert!(started.elapsed() >= Duration::from_secs(3));
    assert_eq!(
        all.last().map(|block| data(block)),
        Some(gateway_error("no reply within 3 s", "first_token_timeout")),
        "{all:?}"
    );
    finish(setup, gateway);
}

#[test]
fn s8_5_s8_6_a_plain_reply_is_cut_off_when_its_body_is_late_or_stalls() {
    for (test, hold, settings) in [
        (
            "s8_5_plain_body_late",
            0,
            "[timeouts]\nfirst_token_seconds = 1\n",
        ),
        (
            "s8_6_plain_body_stalls",
            2,
            "[timeouts]\nstream_stall_seconds = 1\n",
        ),
    ] {
        let reply = Reply {
            plain_piece_bytes: Some(20),
            hold: Some(Hold::AfterChunks(hold)),
            ..Reply::default()
        };
        let (setup, gateway, found) = ready_model(test, reply, settings);
        let started = Instant::now();
        let error = cut_off_plain_chat(&found);
        assert!(started.elapsed() >= Duration::from_secs(1), "{test}");
        assert!(error.contains("ended inside the body"), "{test}: {error}");
        finish(setup, gateway);
    }
}

#[test]
fn s8_5_s8_6_a_slow_but_steady_plain_reply_comes_whole() {
    let reply = Reply {
        plain_piece_bytes: Some(40),
        chunk_delay_ms: 450,
        ..Reply::default()
    };
    let settings = "[timeouts]\nfirst_token_seconds = 1\nstream_stall_seconds = 1\n";
    let (setup, gateway, found) = ready_model("s8_6_slow_plain", reply, settings);
    let started = Instant::now();
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &chat(&json!({"stream": false})),
    )
    .unwrap();
    assert!(started.elapsed() >= Duration::from_secs(2));
    assert_eq!(answer.status, 200);
    let completion = answer.json().unwrap();
    assert_eq!(
        completion["choices"][0]["message"]["content"],
        "Hello from the fake llama-server."
    );
    finish(setup, gateway);
}
