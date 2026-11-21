use std::time::Duration;

use axum::body::Bytes;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::super::limits::{Clock, Limits};
use super::{Events, Piece, Plain, Splitter, contract_error, data, error_event};

#[test]
fn s8_1_events_split_at_blank_lines_of_either_kind() {
    let mut splitter = Splitter::default();
    assert_eq!(splitter.push(b"data: 1\n\ndata: 2").len(), 1);
    assert!(!splitter.is_empty());
    let events = splitter.push(b"\r\n\r\n: c\n\nda");
    assert_eq!(
        events,
        vec![b"data: 2\r\n\r\n".to_vec(), b": c\n\n".to_vec()]
    );
    assert_eq!(splitter.take(), b"da");
    assert!(splitter.is_empty());
    assert_eq!(
        data(b"event: x\ndata: a\ndata:b\n\n").as_deref(),
        Some("a\nb")
    );
    assert_eq!(data(b": comment\n\n"), None);
}

#[test]
fn s8_8_the_model_servers_error_object_gets_the_contracts_type_and_code() {
    let context = contract_error(&json!({
        "code": 400, "message": "the request exceeds the available context size",
        "type": "exceed_context_size_error", "n_prompt_tokens": 5000, "n_ctx": 4096,
    }));
    assert_eq!(
        serde_json::to_string(&context).unwrap(),
        r#"{"code":"upstream_client_error","message":"the request exceeds the available context size","type":"invalid_request_error","n_prompt_tokens":5000,"n_ctx":4096}"#
    );
    let kinds = |error: Value| {
        let out = contract_error(&error);
        (out["type"].clone(), out["code"].clone())
    };
    assert_eq!(
        kinds(json!({"code": 429, "message": "busy"})),
        (json!("rate_limit_error"), json!("upstream_rate_limited"))
    );
    assert_eq!(
        kinds(json!({"code": 500, "message": "x", "type": "invalid_request_error"})),
        (json!("server_error"), json!("upstream_error"))
    );
    assert_eq!(
        kinds(json!({"message": "x", "type": "invalid_request_error"})),
        (
            json!("invalid_request_error"),
            json!("upstream_client_error")
        )
    );
    assert_eq!(
        kinds(json!({"message": "x", "type": "server_error"})),
        (json!("server_error"), json!("upstream_error"))
    );
    assert_eq!(
        contract_error(&json!("plain words"))["message"],
        "plain words"
    );
}

#[test]
fn s8_8_an_error_event_keeps_its_other_lines_and_non_json_passes() {
    let event =
        b"event: error\ndata: {\"error\":{\"code\":503,\"message\":\"Loading model\"},\"x\":1}\n\n";
    let data_text = data(event).unwrap();
    let out = String::from_utf8(error_event(event, &data_text).unwrap()).unwrap();
    assert_eq!(
        out,
        "event: error\ndata: {\"error\":{\"code\":\"upstream_error\",\"message\":\"Loading model\",\"type\":\"server_error\"},\"x\":1}\n\n"
    );
    assert_eq!(error_event(b"data: oops\n\n", "oops"), None);
    assert_eq!(error_event(b"data: {\"a\":1}\n\n", "{\"a\":1}"), None);
}

/// Feeds `pieces` (each after `pause`) to a relayed stream with a
/// keep-alive of `keepalive` and collects what it sends.
async fn relay(pieces: Vec<(Duration, Piece)>, keepalive: Duration) -> String {
    let (sender, receiver) = mpsc::channel(16);
    tokio::spawn(async move {
        for (pause, piece) in pieces {
            tokio::time::sleep(pause).await;
            if sender.send(piece).await.is_err() {
                return;
            }
        }
    });
    let limits = Limits {
        keepalive,
        first_word: None,
        stall: Duration::from_secs(120),
    };
    let mut events = Events::new(receiver, Clock::start(limits, Instant::now()), "m");
    let mut out = Vec::new();
    while let Some(bytes) = events.next().await {
        out.extend_from_slice(&bytes);
    }
    String::from_utf8(out).unwrap()
}

fn bytes(text: &'static str) -> Piece {
    Piece::Bytes(Bytes::from_static(text.as_bytes()))
}

const NOW: Duration = Duration::ZERO;

#[tokio::test]
async fn a_whole_stream_passes_unchanged() {
    let stream = "data: {\"a\":1}\n\ndata: {\"b\":2}\n\ndata: [DONE]\n\n";
    let out = relay(
        vec![(NOW, bytes(stream)), (NOW, Piece::End)],
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(out, stream);
}

#[tokio::test]
async fn s8_1_keep_alives_go_only_between_events_while_the_model_server_is_silent() {
    let keepalive = Duration::from_millis(100);
    let out = relay(
        vec![
            (NOW, bytes("data: {\"a\":1}\n\ndata: {\"b\"")),
            (Duration::from_millis(350), bytes(":2}\n\n")),
            (Duration::from_millis(350), bytes("data: [DONE]\n\n")),
            (NOW, Piece::End),
        ],
        keepalive,
    )
    .await;
    // Held in the middle of an event: nothing added there.
    let (first, rest) = out.split_once("data: {\"b\":2}\n\n").unwrap();
    assert_eq!(first, "data: {\"a\":1}\n\n");
    // Silent between events: keep-alives.
    let between = rest.strip_suffix("data: [DONE]\n\n").unwrap();
    assert!(between.len() >= ": keep-alive\n\n".len() * 2, "{out:?}");
    assert_eq!(between.replace(": keep-alive\n\n", ""), "", "{out:?}");
}

#[tokio::test]
async fn s8_1_keep_alives_are_sent_before_the_first_event_too() {
    let out = relay(
        vec![
            (Duration::from_millis(250), bytes("data: [DONE]\n\n")),
            (NOW, Piece::End),
        ],
        Duration::from_millis(100),
    )
    .await;
    assert!(out.starts_with(": keep-alive\n\n"), "{out:?}");
    assert!(out.ends_with("\n\ndata: [DONE]\n\n"), "{out:?}");
}

#[tokio::test]
async fn s8_7_a_broken_stream_ends_with_one_transport_error_event() {
    let out = relay(
        vec![
            (NOW, bytes("data: {\"a\":1}\n\ndata: {\"half")),
            (NOW, Piece::Broke("connection reset".to_owned())),
        ],
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        out,
        "data: {\"a\":1}\n\ndata: {\"error\":{\"message\":\"could not reach llama-server for model m: connection reset\",\"type\":\"server_error\",\"code\":\"upstream_transport\"}}\n\n"
    );
}

#[tokio::test]
async fn s8_7_a_stream_ending_without_done_gets_the_error_event_after_a_blank_line() {
    let out = relay(
        vec![
            (NOW, bytes("data: {\"a\":1}\n\ndata: {\"b\":2}")),
            (NOW, Piece::End),
        ],
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        out,
        "data: {\"a\":1}\n\ndata: {\"b\":2}\n\ndata: {\"error\":{\"message\":\"could not reach llama-server for model m: its reply ended without data: [DONE]\",\"type\":\"server_error\",\"code\":\"upstream_transport\"}}\n\n"
    );
    // [DONE] without its blank line is still the end.
    let out = relay(
        vec![(NOW, bytes("data: [DONE]")), (NOW, Piece::End)],
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(out, "data: [DONE]");
}

#[tokio::test]
async fn s8_8_the_model_servers_error_event_ends_the_stream_without_done() {
    let out = relay(
        vec![
            (NOW, bytes("data: {\"a\":1}\n\ndata: {\"error\":{\"code\":400,\"message\":\"too long\",\"type\":\"exceed_context_size_error\"}}\n\ndata: {\"late\":1}\n\n")),
            (NOW, Piece::End),
        ],
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        out,
        "data: {\"a\":1}\n\ndata: {\"error\":{\"code\":\"upstream_client_error\",\"message\":\"too long\",\"type\":\"invalid_request_error\"}}\n\n"
    );
}

#[tokio::test]
async fn s8_7_nothing_is_added_after_done_when_the_connection_then_breaks() {
    let out = relay(
        vec![
            (NOW, bytes("data: {\"a\":1}\n\ndata: [DONE]\n\n")),
            (NOW, Piece::Broke("connection reset".to_owned())),
        ],
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(out, "data: {\"a\":1}\n\ndata: [DONE]\n\n");
}

/// Limits of `keepalive`, `first_word` and `stall`, in milliseconds.
fn millis(keepalive: u64, first_word: Option<u64>, stall: u64) -> Limits {
    Limits {
        keepalive: Duration::from_millis(keepalive),
        first_word: first_word.map(Duration::from_millis),
        stall: Duration::from_millis(stall),
    }
}

/// Sends `pieces` (each after `pause`) into a new channel, then nothing
/// more, for ever; the channel's receiver, and a sender that tells whether
/// the receiver was closed (the model server's reply dropped).
fn feed(pieces: Vec<(Duration, Piece)>) -> (mpsc::Receiver<Piece>, mpsc::Sender<Piece>) {
    let (sender, receiver) = mpsc::channel(16);
    let watch = sender.clone();
    tokio::spawn(async move {
        for (pause, piece) in pieces {
            tokio::time::sleep(pause).await;
            if sender.send(piece).await.is_err() {
                return;
            }
        }
        sender.closed().await;
    });
    (receiver, watch)
}

/// Feeds `pieces` to a relayed stream whose clock started `before` ago,
/// within `limits`: what it sends, how long it took, and whether it dropped
/// the model server's reply.
async fn timed(
    pieces: Vec<(Duration, Piece)>,
    limits: Limits,
    before: Duration,
) -> (String, Duration, bool) {
    let (receiver, watch) = feed(pieces);
    let started = Instant::now();
    let clock = Clock::start(limits, started.checked_sub(before).unwrap());
    let mut events = Events::new(receiver, clock, "m");
    let mut out = Vec::new();
    while let Some(bytes) = events.next().await {
        out.extend_from_slice(&bytes);
    }
    let took = started.elapsed();
    (String::from_utf8(out).unwrap(), took, watch.is_closed())
}

/// The Gateway's error event with `message` and `code` (S-8.7).
fn gateway_error(message: &str, code: &str) -> String {
    format!(
        "data: {}\n\n",
        json!({"error": {"message": message, "type": "server_error", "code": code}})
    )
}

const MS: Duration = Duration::from_millis(1);

#[tokio::test]
async fn s8_5_s8_7_a_first_word_that_never_comes_ends_the_stream_with_its_error_event() {
    let (out, took, dropped) = timed(vec![], millis(100, Some(300), 60_000), Duration::ZERO).await;
    let rest = out.replace(": keep-alive\n\n", "");
    assert_eq!(
        rest,
        gateway_error("no reply within 0 s", "first_token_timeout")
    );
    assert!(out.starts_with(": keep-alive\n\n"), "{out:?}");
    assert!(took >= 290 * MS, "{took:?}");
    assert!(dropped, "the model server's reply was not dropped");
}

#[tokio::test]
async fn s8_5_time_before_the_headers_counts_against_the_first_word() {
    // 250 ms went by before the reply's headers; the first word 100 ms
    // later is too late for a 300 ms limit.
    let (out, took, _) = timed(
        vec![(100 * MS, bytes("data: {\"a\":1}\n\n"))],
        millis(5000, Some(300), 60_000),
        250 * MS,
    )
    .await;
    assert_eq!(
        out,
        gateway_error("no reply within 0 s", "first_token_timeout")
    );
    assert!(took < 100 * MS, "{took:?}");
}

#[tokio::test]
async fn s8_5_progress_restarts_the_first_word_clock_but_is_not_the_first_word() {
    let progress = |processed: u32| {
        Piece::Bytes(Bytes::from(format!(
            "data: {}\n\n",
            json!({"choices": [], "prompt_progress": {"processed": processed, "total": 99}})
        )))
    };
    let (out, took, dropped) = timed(
        vec![
            (200 * MS, progress(10)),
            (200 * MS, progress(20)),
            // Not larger: does not start the clock again.
            (200 * MS, progress(20)),
        ],
        millis(5000, Some(300), 60_000),
        Duration::ZERO,
    )
    .await;
    // Ends 300 ms after the progress at 400 ms, not after the one at 600.
    assert!(took >= 690 * MS && took < 850 * MS, "{took:?}");
    assert!(
        out.ends_with(&gateway_error("no reply within 0 s", "first_token_timeout")),
        "{out:?}"
    );
    assert_eq!(out.matches("prompt_progress").count(), 3, "{out:?}");
    assert!(dropped);
}

#[tokio::test]
async fn s8_6_s8_7_a_stall_mid_stream_ends_it_and_keep_alives_do_not_reset_the_clock() {
    let (out, took, dropped) = timed(
        vec![(NOW, bytes("data: {\"a\":1}\n\ndata: {\"b\""))],
        millis(50, Some(10_000), 400),
        Duration::ZERO,
    )
    .await;
    // Held in the middle of an event: no keep-alive, and the half event is
    // dropped; the error stands on its own.
    assert_eq!(
        out,
        format!(
            "data: {{\"a\":1}}\n\n{}",
            gateway_error("the reply stalled for 0 s", "stream_stall_timeout")
        )
    );
    assert!(took >= 390 * MS, "{took:?}");
    assert!(dropped);
    // Between events: keep-alives every 50 ms, and still the stall at 400.
    let (out, took, _) = timed(
        vec![(NOW, bytes("data: {\"a\":1}\n\n"))],
        millis(50, Some(10_000), 400),
        Duration::ZERO,
    )
    .await;
    assert!(out.matches(": keep-alive\n\n").count() >= 4, "{out:?}");
    assert!(out.ends_with(&gateway_error(
        "the reply stalled for 0 s",
        "stream_stall_timeout"
    )));
    assert!(took >= 390 * MS && took < 700 * MS, "{took:?}");
}

#[tokio::test]
async fn s8_5_s8_6_a_slow_but_steady_stream_is_never_cut() {
    // Each piece well within the stall limit (100 ms of 600, room for a busy
    // computer); the whole more than three times longer than both limits.
    let mut pieces: Vec<(Duration, Piece)> = (0..20)
        .map(|_| (100 * MS, bytes("data: {\"a\":1}\n\n")))
        .collect();
    pieces.push((100 * MS, bytes("data: [DONE]\n\n")));
    pieces.push((NOW, Piece::End));
    let (out, took, _) = timed(pieces, millis(5000, Some(600), 600), Duration::ZERO).await;
    assert!(took >= 2000 * MS, "{took:?}");
    assert!(!out.contains("error"), "{out:?}");
    assert_eq!(out.matches("data: {\"a\":1}").count(), 20);
    assert!(out.ends_with("data: [DONE]\n\n"));
}

#[tokio::test]
async fn s8_6_nothing_is_added_after_done_when_the_model_server_then_stalls() {
    let (out, _, dropped) = timed(
        vec![(NOW, bytes("data: {\"a\":1}\n\ndata: [DONE]\n\n"))],
        millis(5000, None, 200),
        Duration::ZERO,
    )
    .await;
    assert_eq!(out, "data: {\"a\":1}\n\ndata: [DONE]\n\n");
    assert!(dropped);
}

/// What a plain body relays from `pieces` within `limits`: its bytes, the
/// reason it was cut off, if it was, and whether it dropped the model
/// server's reply.
async fn plain(pieces: Vec<(Duration, Piece)>, limits: Limits) -> (String, Option<String>, bool) {
    let (receiver, watch) = feed(pieces);
    let mut body = Plain {
        pieces: receiver,
        clock: Clock::start(limits, Instant::now()),
    };
    let mut out = Vec::new();
    let mut cut = None;
    while let Some(next) = body.next().await {
        match next {
            Ok(bytes) => out.extend_from_slice(&bytes),
            Err(error) => {
                cut = Some(error.to_string());
                break;
            }
        }
    }
    (String::from_utf8(out).unwrap(), cut, watch.is_closed())
}

#[tokio::test]
async fn s8_5_s8_6_a_plain_reply_is_cut_off_when_its_body_is_late_or_stalls() {
    let limits = millis(50, Some(300), 300);
    let (out, cut, dropped) = plain(vec![], limits).await;
    assert_eq!(
        (out.as_str(), cut.as_deref(), dropped),
        ("", Some("no reply within 0 s"), true)
    );
    let (out, cut, dropped) = plain(vec![(NOW, bytes("{\"id\":"))], limits).await;
    assert_eq!(
        (out.as_str(), cut.as_deref(), dropped),
        ("{\"id\":", Some("the reply stalled for 0 s"), true)
    );
    // Slow but steady: whole.
    let pieces = vec![
        (200 * MS, bytes("{\"id\":")),
        (200 * MS, bytes("1,")),
        (200 * MS, bytes("\"x\":2}")),
        (NOW, Piece::End),
    ];
    let (out, cut, _) = plain(pieces, limits).await;
    assert_eq!((out.as_str(), cut), ("{\"id\":1,\"x\":2}", None));
}
