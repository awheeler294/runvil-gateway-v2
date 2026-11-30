//! Workshop's own test files replayed against the running Gateway with the
//! stand-in speech runtime (C-9.2, C-9.3, S-23.10): every sequence of
//! `valid-sequences.json`, each server event checked for exactly its keys
//! and the sequence's server events waited for in order, and every refused
//! event of `invalid-sequences.json` answered with its `error`.
//!
//! The sequences are fragments of a session, so each runs on a fresh one,
//! with what its setup needs: speech the stand-in hears where the sequence
//! expects interim text (Workshop's few samples hear nothing), a failing
//! accurate model for the failed-pass sequences, and a slow one for the
//! sequences with four items finishing. Matched beyond the type: the whole
//! `error`, the item ids (Workshop's bound to the Gateway's as they first
//! appear) and a completed item's text (the stand-in's, since Workshop's
//! texts come from its own speech). A missing `param` and `"param": null`
//! count as the same (S-23.10's "(none)"). `excessive_queue_lag` has an
//! inside test only: the Gateway's measure (8 cancelled passes still
//! unfinished, decision 625) cannot be reached from outside in time.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use base64::Engine as _;
use futures_util::SinkExt as _;
use serde_json::{Map, Value, json};

use super::kit::{Plan, finish, script};
use super::live::{
    EVENT_WAIT, Socket, append, audio, block_on, drain, loud, next_event, open_keyed, send, silent,
    until,
};
use super::session::ready;
use gateway_conformance::discovery::Discovery;

const COMPLETED: &str = "conversation.item.input_audio_transcription.completed";

fn fixture(name: &str) -> Map<String, Value> {
    let text = match name {
        "valid" => include_str!("fixtures/realtime/valid-sequences.json"),
        _ => include_str!("fixtures/realtime/invalid-sequences.json"),
    };
    serde_json::from_str(text).unwrap()
}

/// `error` with a `null` `param` left out.
fn normalized(error: &Value) -> Value {
    let mut error = error.clone();
    if let Some(object) = error.as_object_mut()
        && object.get("param") == Some(&Value::Null)
    {
        object.remove("param");
    }
    error
}

/// What a completed item's text must be: the stand-in's, not Workshop's.
#[derive(Clone, Copy)]
enum Text {
    /// Exactly this.
    Exact(&'static str),
    /// A non-empty start of this (how many words the stand-in heard
    /// depends on how the audio was cut).
    Prefix(&'static str),
}

/// One fresh session replaying a sequence: the events the Gateway sent,
/// how far they have been matched, and Workshop's item ids bound to the
/// Gateway's.
struct Replay {
    name: String,
    socket: Socket,
    got: Vec<Value>,
    cursor: usize,
    ids: HashMap<String, String>,
    text: Text,
    /// Which of two items finishes first depends on the passes' timing,
    /// so their order is not checked; the reverse order itself has an
    /// inside test (S-23.7).
    ordered: bool,
    /// Item ids only checked to be ids (see the four-items test).
    loose_ids: bool,
}

impl Replay {
    async fn new(found: &Discovery, name: &str, text: Text) -> Self {
        let mut socket = open_keyed(found).await;
        let first = next_event(&mut socket).await;
        Self {
            name: name.to_owned(),
            socket,
            got: vec![first],
            cursor: 0,
            ids: HashMap::new(),
            text,
            ordered: name != "overlapping_items_reverse_completion",
            loose_ids: false,
        }
    }

    /// Whether Workshop's item id `want` names the Gateway's `got`: the one
    /// bound to it, or, before it is bound, any id not bound to another.
    fn same_item(&self, want: &Value, got: &Value) -> bool {
        match (want, got) {
            (Value::Null, Value::Null) => true,
            (Value::String(_), Value::String(_)) if self.loose_ids => true,
            (Value::String(want), Value::String(got)) => match self.ids.get(want) {
                Some(bound) => bound == got,
                None => !self.ids.values().any(|bound| bound == got),
            },
            _ => false,
        }
    }

    /// Whether `event` is the Gateway's `want`: its type, its whole
    /// `error`, its item ids and a completed item's text.
    fn matches(&self, want: &Value, event: &Value) -> bool {
        let same = |pointer: &str| {
            want.pointer(pointer)
                .is_none_or(|id| self.same_item(id, event.pointer(pointer).unwrap_or(&Value::Null)))
        };
        event["type"] == want["type"]
            && want
                .get("error")
                .is_none_or(|error| normalized(error) == normalized(&event["error"]))
            && same("/item_id")
            && same("/previous_item_id")
            && same("/item/id")
            && (want["type"] != COMPLETED || self.text_matches(&event["transcript"]))
    }

    fn text_matches(&self, got: &Value) -> bool {
        let Some(got) = got.as_str() else {
            return false;
        };
        match self.text {
            Text::Exact(text) => got == text,
            Text::Prefix(text) => !got.is_empty() && text.starts_with(got),
        }
    }

    /// Waits, within the event wait, for the Gateway's event matching
    /// `want` after the last one matched (anywhere when unordered).
    async fn expect(&mut self, want: &Value) {
        let deadline = Instant::now() + EVENT_WAIT;
        loop {
            let from = if self.ordered { self.cursor } else { 0 };
            if let Some(at) = (from..self.got.len()).find(|&at| self.matches(want, &self.got[at])) {
                for pointer in ["/item_id", "/item/id"] {
                    let (Some(want), Some(got)) = (
                        want.pointer(pointer).and_then(Value::as_str),
                        self.got[at].pointer(pointer).and_then(Value::as_str),
                    ) else {
                        continue;
                    };
                    self.ids.insert(want.to_owned(), got.to_owned());
                }
                if self.ordered {
                    self.cursor = at + 1;
                }
                return;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            let Ok(event) = tokio::time::timeout(left, next_event(&mut self.socket)).await else {
                panic!("{}: no {want} in order among {:#?}", self.name, self.got);
            };
            self.got.push(event);
        }
    }

    /// Keeps reading for `time` (pacing streamed audio).
    async fn read_for(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while let Ok(event) = tokio::time::timeout(
            end.saturating_duration_since(Instant::now()),
            next_event(&mut self.socket),
        )
        .await
        {
            self.got.push(event);
        }
    }

    /// Streams loud audio in `parts` of 600 ms, in real time.
    async fn speak(&mut self, parts: usize) {
        for _ in 0..parts {
            append(&mut self.socket, &loud(600)).await;
            self.read_for(Duration::from_millis(600)).await;
        }
    }
}

/// Replays the valid sequence `name` on a fresh session, each server event
/// waited for in order.
async fn replay(found: &Discovery, name: &str, sequence: &Value, text: Text) {
    let mut replay = Replay::new(found, name, text).await;
    let speech_parts = match name {
        "hypothesis_negotiation" | "producer_hypothesis_ownership" => 5,
        "standard_live_deltas_before_commit" => 12,
        _ => 0,
    };
    // Speech streamed in place of Workshop's few samples, not committed yet.
    let mut uncommitted_speech = false;
    for event in sequence["events"].as_array().unwrap() {
        let message = &event["message"];
        if event["direction"] == "server" {
            if message["type"] == COMPLETED && std::mem::take(&mut uncommitted_speech) {
                let commit = json!({"type": "input_audio_buffer.commit"});
                send(&mut replay.socket, &commit).await;
            }
            replay.expect(message).await;
            continue;
        }
        if speech_parts > 0 && message["type"] == "input_audio_buffer.append" {
            replay.speak(speech_parts).await;
            uncommitted_speech = true;
            continue;
        }
        send(&mut replay.socket, message).await;
        if message["type"] == "input_audio_buffer.commit" {
            uncommitted_speech = false;
        }
        if name == "producer_hypothesis_ownership" {
            replay.speak(speech_parts).await;
        }
    }
}

#[test]
fn c9_2_c9_3_every_valid_sequence_replays_with_exact_keys() {
    let plan = Plan {
        fast: script(&["ask", "not", "what", "your", "country", "can", "do", "for"]),
        ..Plan::default()
    };
    let (kit, gateway, found) = ready("c9_2_c9_3_valid_sequences", &plan);
    let held = [
        "pending_precommit_failure_clear",
        "pending_precommit_failure_commit",
        "saturated_commit_retry",
    ];
    block_on(async {
        for (name, sequence) in fixture("valid") {
            if held.contains(&name.as_str()) {
                continue;
            }
            let text = match name.as_str() {
                "hypothesis_negotiation"
                | "producer_hypothesis_ownership"
                | "standard_live_deltas_before_commit" => Text::Prefix("ask not what"),
                // Workshop's audio is silence.
                _ => Text::Exact(""),
            };
            replay(&found, &name, &sequence, text).await;
        }
    });
    finish(kit, gateway);
}

/// One loud second and the silence that closes it, so its accurate pass
/// runs before the commit.
fn closed_stretch() -> String {
    let mut samples = vec![16_384_i16; 24_000];
    samples.extend(vec![0; 24 * 2_600]);
    audio(&samples)
}

/// Sends `message` until its error comes back (the accurate pass has
/// failed by then); the error.
async fn refused_until_failed(socket: &mut Socket, message: &Value) -> Value {
    let started = Instant::now();
    loop {
        send(socket, message).await;
        for event in drain(socket, Duration::from_millis(200)).await {
            if event["type"] == "error" {
                return event;
            }
        }
        assert!(started.elapsed() < EVENT_WAIT, "the pass never failed");
    }
}

#[test]
fn c9_2_c9_3_s23_10_a_failed_accurate_pass_replays_with_its_events() {
    let plan = Plan {
        accurate: json!({"words": ["ask"], "fail": "the accurate pass fails"})
            .to_string()
            .into_bytes(),
        ..Plan::default()
    };
    let (kit, gateway, found) = ready("c9_2_failed_accurate_pass", &plan);
    let (valid, invalid) = (fixture("valid"), fixture("invalid"));
    let row = &invalid["append_after_precommit_failure"];
    block_on(async {
        for name in [
            "pending_precommit_failure_clear",
            "pending_precommit_failure_commit",
        ] {
            let mut replay = Replay::new(&found, name, Text::Exact("")).await;
            append(&mut replay.socket, &closed_stretch()).await;
            // Whole samples, so the waiting appends leave no odd byte.
            let mut probe = row["input"]["message"].clone();
            probe["audio"] = "AAA=".into();
            let error = refused_until_failed(&mut replay.socket, &probe).await;
            assert_eq!(
                normalized(&error["error"]),
                normalized(&row["expected_error"]["error"]),
                "{name}"
            );
            let last = if name.ends_with("clear") {
                "input_audio_buffer.clear"
            } else {
                "input_audio_buffer.commit"
            };
            send(&mut replay.socket, &json!({ "type": last })).await;
            for event in valid[name]["events"].as_array().unwrap() {
                if event["direction"] == "server" {
                    replay.expect(&event["message"]).await;
                }
            }
        }
        // A failure after the commit ends the item (S-23.10).
        let mut socket = open_keyed(&found).await;
        next_event(&mut socket).await;
        append(&mut socket, &loud(1_000)).await;
        send(&mut socket, &json!({"type": "input_audio_buffer.commit"})).await;
        let failed = "conversation.item.input_audio_transcription.failed";
        let (failed, _) = until(&mut socket, failed).await;
        assert_eq!(
            failed["error"],
            json!({
                "type": "server_error",
                "code": "transcription_failed",
                "message": "Authoritative transcription failed",
                "param": "audio"
            })
        );
    });
    finish(kit, gateway);
}

#[test]
fn c9_2_c9_3_s23_10_four_items_finishing_and_30_seconds_held_replay_with_their_errors() {
    // Each accurate pass takes 8 s, so the four items are still finishing
    // however slowly this client runs.
    let plan = Plan {
        accurate: json!({"words": ["ask"], "delay_ms": 8_000})
            .to_string()
            .into_bytes(),
        ..Plan::default()
    };
    let (kit, gateway, found) = ready("c9_2_four_items_finishing", &plan);
    let (valid, invalid) = (fixture("valid"), fixture("invalid"));
    block_on(async {
        let mut replay = Replay::new(&found, "saturated_commit_retry", Text::Exact("")).await;
        // Workshop's sequence has the latest item finish first and become
        // the retry's previous item; here items finish in commit order, so
        // the ids are only checked to be ids.
        replay.loose_ids = true;
        for _ in 0..4 {
            append(&mut replay.socket, &loud(500)).await;
            let commit = json!({"type": "input_audio_buffer.commit"});
            send(&mut replay.socket, &commit).await;
            replay
                .expect(&json!({"type": "conversation.item.created"}))
                .await;
        }
        // The row's own commit, then the sequence's.
        let row = &invalid["maximum_committed_items"];
        append(&mut replay.socket, &silent(100)).await;
        send(&mut replay.socket, &row["input"]["message"]).await;
        replay.expect(&row["expected_error"]).await;
        let sequence = &valid["saturated_commit_retry"];
        for event in sequence["events"].as_array().unwrap() {
            if event["direction"] == "server" {
                replay.expect(&event["message"]).await;
            } else {
                send(&mut replay.socket, &event["message"]).await;
            }
        }

        // 30 seconds held while the accurate passes wait.
        let row = &invalid["maximum_unfinalized_audio"];
        let mut held = open_keyed(&found).await;
        next_event(&mut held).await;
        append(&mut held, &loud(30_000)).await;
        send(&mut held, &row["input"]["message"]).await;
        let (error, _) = until(&mut held, "error").await;
        assert_eq!(
            normalized(&error["error"]),
            normalized(&row["expected_error"]["error"])
        );
    });
    finish(kit, gateway);
}

/// Opens a fresh session and does what `setup` asks before the row's event.
async fn set_up(found: &Discovery, setup: &Value) -> Socket {
    let mut socket = open_keyed(found).await;
    next_event(&mut socket).await;
    if let Some(millis) = setup["buffered_audio_ms"].as_u64() {
        append(&mut socket, &silent(usize::try_from(millis).unwrap())).await;
    }
    if let Some(bytes) = setup["pending_pcm_bytes"].as_array() {
        let bytes: Vec<u8> = bytes
            .iter()
            .map(|byte| u8::try_from(byte.as_u64().unwrap()).unwrap())
            .collect();
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        append(&mut socket, &encoded).await;
    }
    socket
}

#[test]
fn s23_10_every_refused_event_of_workshops_file_gets_its_error_and_the_session_goes_on() {
    let (kit, gateway, found) = ready("s23_10_refused_events", &Plan::default());
    let elsewhere = [
        "append_after_precommit_failure",
        "maximum_committed_items",
        "maximum_unfinalized_audio",
        "excessive_queue_lag",
    ];
    block_on(async {
        for (name, row) in fixture("invalid") {
            if elsewhere.contains(&name.as_str()) {
                continue;
            }
            let input = &row["input"];
            let mut socket = set_up(&found, &input["setup"]).await;
            if let Some(text) = input["wire_text"].as_str() {
                socket
                    .send(tokio_tungstenite::tungstenite::Message::Text(text.into()))
                    .await
                    .unwrap();
            } else {
                let mut message = input["message"].clone();
                if let Some(bytes) = input["materialize"]["decoded_audio_bytes"].as_u64() {
                    let audio = vec![0_u8; usize::try_from(bytes).unwrap()];
                    message["audio"] = base64::engine::general_purpose::STANDARD
                        .encode(audio)
                        .into();
                }
                send(&mut socket, &message).await;
            }
            let (error, _) = until(&mut socket, "error").await;
            assert_eq!(
                normalized(&error["error"]),
                normalized(&row["expected_error"]["error"]),
                "{name}"
            );
            // The session goes on with its settings unchanged.
            send(
                &mut socket,
                &json!({"type": "session.update", "session": {"type": "transcription"}}),
            )
            .await;
            let (updated, _) = until(&mut socket, "session.updated").await;
            assert_eq!(updated["session"]["include"], json!([]), "{name}");
        }
    });
    finish(kit, gateway);
}
