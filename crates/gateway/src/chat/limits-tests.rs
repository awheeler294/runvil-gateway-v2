use std::time::Duration;

use serde_json::json;
use tokio::time::Instant;

use super::{Clock, Expired, Kind, Limits, kind};

const SECOND: Duration = Duration::from_secs(1);

fn limits(first_word: Option<u64>, stall: u64) -> Limits {
    Limits::from_seconds(5, first_word.unwrap_or(0), stall)
}

#[test]
fn s8_5_s8_6_the_settings_seconds_become_the_limits_and_0_is_no_first_word_limit() {
    assert_eq!(
        Limits::from_seconds(5, 1200, 120),
        Limits {
            keepalive: 5 * SECOND,
            first_word: Some(1200 * SECOND),
            stall: 120 * SECOND,
        }
    );
    assert_eq!(Limits::from_seconds(5, 0, 120).first_word, None);
    // A first-word limit too far away to count is none, never a panic.
    let clock = Clock::start(Limits::from_seconds(5, u64::MAX, 1), Instant::now());
    assert_eq!(clock.first_by(), None);
}

#[test]
fn s8_5_the_headers_and_first_word_share_one_deadline_from_the_start() {
    let start = Instant::now();
    let clock = Clock::start(limits(Some(20), 120), start);
    assert_eq!(clock.first_by(), Some(start + 20 * SECOND));
    assert_eq!(
        clock.next(),
        Some((start + 20 * SECOND, Expired::FirstWord))
    );
    // No first-word limit and nothing come yet: nothing runs.
    assert_eq!(Clock::start(limits(None, 120), start).next(), None);
}

#[test]
fn s8_6_once_bytes_come_the_stall_clock_runs_and_the_earlier_deadline_counts() {
    let start = Instant::now();
    let mut clock = Clock::start(limits(Some(20), 3), start);
    clock.piece(start + SECOND);
    assert_eq!(clock.next(), Some((start + 4 * SECOND, Expired::Stall)));
    clock.piece(start + 18 * SECOND);
    assert_eq!(
        clock.next(),
        Some((start + 20 * SECOND, Expired::FirstWord))
    );
    clock.first_word();
    assert_eq!(clock.next(), Some((start + 21 * SECOND, Expired::Stall)));
    // Without a first-word limit, the stall clock alone.
    let mut clock = Clock::start(limits(None, 3), start);
    clock.piece(start);
    assert_eq!(clock.next(), Some((start + 3 * SECOND, Expired::Stall)));
}

#[test]
fn s8_5_growing_progress_restarts_the_first_word_clock_and_is_not_the_first_word() {
    let start = Instant::now();
    let mut clock = Clock::start(limits(Some(10), 120), start);
    let event = |processed: u64| {
        json!({"choices": [], "prompt_progress": {"total": 100, "cache": 0, "processed": processed, "time_ms": 5}}).to_string()
    };
    clock.event(Some(&event(10)), start + 4 * SECOND);
    assert_eq!(clock.first_by(), Some(start + 14 * SECOND));
    // Not larger than before: no restart.
    clock.event(Some(&event(10)), start + 6 * SECOND);
    assert_eq!(clock.first_by(), Some(start + 14 * SECOND));
    clock.event(Some(&event(50)), start + 8 * SECOND);
    assert_eq!(clock.first_by(), Some(start + 18 * SECOND));
    // A comment or any other event is the first word.
    clock.event(None, start + 9 * SECOND);
    assert_eq!(clock.first_by(), None);
    // Once it came, nothing starts it again.
    clock.event(Some(&event(90)), start + 10 * SECOND);
    assert_eq!(clock.first_by(), None);
}

#[test]
fn s8_5_what_counts_as_a_progress_event() {
    let progress_of = |value: serde_json::Value| kind(&value.to_string());
    let bar = json!({"processed": 7, "total": 9});
    assert_eq!(
        progress_of(json!({"prompt_progress": bar})),
        Kind::Progress(Some(7))
    );
    assert_eq!(
        progress_of(
            json!({"prompt_progress": bar, "usage": null, "choices": [{"delta": {"content": ""}, "finish_reason": null}]})
        ),
        Kind::Progress(Some(7))
    );
    assert_eq!(
        progress_of(json!({"prompt_progress": {"total": 9}})),
        Kind::Progress(None)
    );
    for not_progress in [
        json!({"prompt_progress": 7}),
        json!({"prompt_progress": bar, "usage": {"prompt_tokens": 1}}),
        json!({"prompt_progress": bar, "choices": [{"delta": {"content": "Hi"}}]}),
        json!({"prompt_progress": bar, "choices": [{"delta": {"reasoning_content": "Hm"}}]}),
        json!({"prompt_progress": bar, "choices": [{"text": "x"}]}),
        json!({"prompt_progress": bar, "choices": [{"delta": {}, "finish_reason": "stop"}]}),
        json!({"prompt_progress": bar, "choices": [{"delta": {"tool_calls": [{"index": 0}]}}]}),
        json!({"choices": [{"delta": {"role": "assistant"}}]}),
    ] {
        assert_eq!(
            progress_of(not_progress.clone()),
            Kind::Other,
            "{not_progress}"
        );
    }
    assert_eq!(kind("[DONE]"), Kind::Other);
}

#[test]
fn s8_5_s8_6_s8_7_the_messages_and_codes() {
    let clock = Clock::start(limits(Some(1200), 120), Instant::now());
    assert_eq!(
        clock.message(Expired::FirstWord),
        ("no reply within 1200 s".to_owned(), "first_token_timeout")
    );
    assert_eq!(
        clock.message(Expired::Stall),
        (
            "the reply stalled for 120 s".to_owned(),
            "stream_stall_timeout"
        )
    );
    let late = clock.late_headers();
    assert_eq!(late.status().as_u16(), 504);
    assert_eq!(
        late.object(),
        json!({"message": "no reply within 1200 s", "type": "server_error", "code": "first_token_timeout"})
    );
}
