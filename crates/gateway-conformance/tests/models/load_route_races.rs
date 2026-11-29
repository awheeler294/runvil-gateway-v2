//! Milestone 19.7's review (feature 12): load route calls for one model
//! that overlap, and a call whose caller goes away, from outside. Only a
//! call that succeeded counts: a call that fails puts back what was kept
//! before it, never wiping a later call's settings, and its load ends and
//! is undone even when its caller has gone (S-10.6, S-10.4).

use std::io::Write as _;
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{RawResponse, post};
use gateway_fakes::llama::{Control, Start};
use serde_json::{Value, json};

use super::tests::{finish, launch, runs, setup, wait_for_list, wait_for_runs, wait_until};

/// The entry of `m`: a batch of 64.
const ENTRY: &str = "n_batch = 64\n";

/// The load route's answer to `body`.
fn load(found: &Discovery, body: &Value) -> RawResponse {
    post(
        found.port,
        "/admin/load-model",
        &[&found.bearer()],
        &body.to_string(),
    )
    .unwrap()
}

/// The batch size the model server's start `at` was given.
fn batch(setup: &super::tests::Setup, at: usize) -> Option<String> {
    let args = runs(setup)[at].args.argv.clone();
    let place = args.iter().position(|arg| arg == "--batch-size")?;
    args.get(place + 1).cloned()
}

/// Unloads `m`, cancelling its load (S-10.9).
fn unload(found: &Discovery) {
    let body = json!({ "model": "m" }).to_string();
    let answer = post(found.port, "/admin/unload-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
}

/// Starts: the start-up profile's, one held loading until cancelled, and
/// two plain ones.
fn control() -> Control {
    Control {
        starts: vec![
            Start::default(),
            Start {
                load_until_released: true,
                ..Start::default()
            },
            Start::default(),
            Start::default(),
        ],
        ..Control::default()
    }
}

#[test]
fn s10_6_s10_4_a_failed_call_never_wipes_a_later_call_s_settings() {
    // The second start never becomes ready: its load fails after 3 s.
    let control = Control {
        starts: vec![
            Start::default(),
            Start {
                never_ready: true,
                ..Start::default()
            },
            Start::default(),
            Start::default(),
        ],
        ..Control::default()
    };
    let setup = setup(
        "load_route_races_overlap",
        &control,
        &[("m", ENTRY)],
        "[timeouts]
load_max_seconds = 3
",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    // A: its load runs until it fails.
    let caller = found.clone();
    let first = thread::spawn(move || {
        load(
            &caller,
            &json!({ "model": "m", "reload": true, "n_batch": 128 }),
        )
    });
    wait_for_runs(&setup, 2);
    // B, while A's load runs: it waits for it (S-10.4).
    let caller = found.clone();
    let second = thread::spawn(move || load(&caller, &json!({ "model": "m", "n_batch": 256 })));
    thread::sleep(Duration::from_millis(500));
    // A fails; B goes on with its own settings.
    let first = first.join().unwrap();
    assert_eq!(first.status, 502, "{}", first.text());
    let second = second.join().unwrap();
    assert_eq!(second.status, 200, "{}", second.text());
    assert_eq!(runs(&setup).len(), 3);
    assert_eq!(batch(&setup, 2).as_deref(), Some("256"));
    // B succeeded, so its settings are kept.
    let again = load(
        &found,
        &json!({ "model": "m", "reload": true, "gpu_layers": "auto" }),
    );
    assert_eq!(again.status, 200, "{}", again.text());
    assert_eq!(batch(&setup, 3).as_deref(), Some("256"));
    finish(setup, gateway);
}

#[test]
fn s10_6_a_call_whose_caller_went_away_is_still_undone_when_it_fails() {
    let setup = setup("load_route_races_gone", &control(), &[("m", ENTRY)], "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    // The call's caller sends it and goes away while its load runs.
    let body = json!({ "model": "m", "reload": true, "n_batch": 512 }).to_string();
    let mut stream = TcpStream::connect(("127.0.0.1", found.port)).unwrap();
    write!(
        stream,
        "POST /admin/load-model HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        found.port,
        found.bearer(),
        body.len()
    )
    .unwrap();
    wait_for_runs(&setup, 2);
    drop(stream);
    thread::sleep(Duration::from_millis(300));
    // Its load fails (cancelled): what was kept before comes back.
    unload(&found);
    wait_until("the cancelled load ending", || {
        (load(&found, &json!({ "model": "m" })).status == 200).then_some(())
    });
    assert_eq!(runs(&setup).len(), 3);
    assert_eq!(batch(&setup, 2).as_deref(), Some("64"));
    finish(setup, gateway);
}

#[test]
fn s10_9_s10_4_an_unload_ends_the_running_call_and_the_calls_waiting_behind_it() {
    let setup = setup("load_route_races_unload", &control(), &[("m", ENTRY)], "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let caller = found.clone();
    let first = thread::spawn(move || {
        load(
            &caller,
            &json!({ "model": "m", "reload": true, "n_batch": 128 }),
        )
    });
    wait_for_runs(&setup, 2);
    let caller = found.clone();
    let second = thread::spawn(move || load(&caller, &json!({ "model": "m", "n_batch": 256 })));
    thread::sleep(Duration::from_millis(500));
    unload(&found);
    for answer in [first.join().unwrap(), second.join().unwrap()] {
        assert_eq!(answer.status, 503, "{}", answer.text());
        let error = answer.json().unwrap()["error"].clone();
        assert_eq!(error["code"], "load_cancelled");
        assert_eq!(error["message"], "model \"m\": loading was cancelled");
    }
    // The model stays unloaded: no waiting call loads it again.
    thread::sleep(Duration::from_millis(500));
    assert_eq!(runs(&setup).len(), 2);
    let progress = super::tests::get(&found, "/admin/load-progress?model=m");
    assert_eq!(progress["phase"], "unloaded");
    // Both calls' settings were dropped: the entry's.
    let again = load(&found, &json!({ "model": "m" }));
    assert_eq!(again.status, 200, "{}", again.text());
    assert_eq!(batch(&setup, 2).as_deref(), Some("64"));
    finish(setup, gateway);
}
