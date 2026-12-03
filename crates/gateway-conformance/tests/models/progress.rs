//! Loads in the progress stream (milestone 24.7, feature 11; S-10.23,
//! C-7.4): Workshop's status bar reads `GET /admin/progress` as
//! `{busy, text}` and nothing else: the first event is the summary now,
//! then one event per change, ending with the idle summary once the load
//! is over. (A reader slower than the changes gets only the newest; that
//! needs more back-pressure than a socket on this computer gives, so it is
//! tested inside, `progress-tests.rs`.)

use std::time::Duration;

use gateway_conformance::events::EventStream;
use gateway_fakes::llama;
use serde_json::{Value, json};

use super::on_request::{held, home};
use super::tests::{NAME, finish, launch, wait_for_list, wait_for_runs};

/// How long a test waits for the next event.
const EVENT: Duration = Duration::from_secs(30);

/// The next event's JSON, which must be exactly `busy` and `text`
/// (C-7.4's golden shape).
fn next(stream: &mut EventStream) -> Value {
    loop {
        let block = stream.next_block(EVENT).unwrap().expect("the stream ended");
        let Some(json) = block.strip_prefix("data: ") else {
            continue;
        };
        let event: Value = serde_json::from_str(json.trim()).unwrap();
        let keys: Vec<_> = event.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["busy", "text"], "{event}");
        assert!(event["busy"].is_boolean() && event["text"].is_string());
        return event;
    }
}

#[test]
fn s10_23_c7_4_a_load_shows_starting_its_name_and_then_the_progress_is_idle() {
    let setup = home("progress_load_text", vec![held()], "");
    let (gateway, found) = launch(&setup);
    wait_for_runs(&setup, 1);
    let mut stream = EventStream::open(found.port, "/admin/progress", &[&found.bearer()]).unwrap();
    assert_eq!(stream.head().status, 200);
    // The first event is the summary now; the load is under way, so it is
    // busy with the model's name and, if the percent is known, below 100.
    let mut event = next(&mut stream);
    while !event["text"].as_str().unwrap().starts_with("Starting ") {
        assert_eq!(event["busy"], json!(true), "{event}");
        event = next(&mut stream);
    }
    assert_eq!(event["busy"], json!(true));
    assert!(
        event["text"]
            .as_str()
            .unwrap()
            .starts_with(&format!("Starting {NAME}")),
        "{event}"
    );
    llama::release_load(&setup.state).unwrap();
    wait_for_list(&found, &[NAME]);
    // The last event is the idle summary, however many percents came first.
    let mut last = next(&mut stream);
    while last["busy"] == json!(true) {
        assert!(
            last["text"].as_str().unwrap().starts_with("Starting "),
            "{last}"
        );
        last = next(&mut stream);
    }
    assert_eq!(last, json!({"busy": false, "text": ""}));
    drop(stream);
    finish(setup, gateway);
}
