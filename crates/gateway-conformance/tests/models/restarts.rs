//! A model whose model server died is started again by the next request
//! (S-1.17), checked from outside with the fake llama-server: its first
//! start exits soon after it is ready. A restart whose request goes away is
//! abandoned (S-1.19).

use std::time::Duration;

use gateway_conformance::http::{post, send_post};
use gateway_fakes::llama::{Control, Reply, Start};
use serde_json::json;

use super::record::{entries, wait_for_entries};
use super::tests::{
    NAME, finish, get, launch, log, runs, setup, wait_for_list, wait_for_runs, wait_until,
    wait_until_closed,
};

/// The fake's starts: the first dies 1.5 s after it is ready, then `next`.
fn dies_then(next: Start) -> Control {
    Control {
        starts: vec![
            Start {
                exit_after_ready_ms: Some(1500),
                ..Start::default()
            },
            next,
        ],
        ..Control::default()
    }
}

/// A chat with [`NAME`], not streamed: its status and body.
fn ask(found: &gateway_conformance::discovery::Discovery) -> (u16, String) {
    let body = json!({
        "model": NAME,
        "messages": [{"role": "user", "content": "Say hello."}],
    });
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &body.to_string(),
    )
    .unwrap();
    (answer.status, answer.text())
}

#[test]
fn s1_17_s1_14_a_request_for_a_model_whose_server_died_starts_it_again_and_is_answered() {
    let setup = setup(
        "a_dead_model_started_again",
        &dies_then(Start::default()),
        &[(NAME, "")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    wait_for_list(&found, &[]);
    wait_for_entries(&setup.home, 0);
    assert!(log(&setup.home).contains("llama-server exited unexpectedly"));
    let (status, text) = ask(&found);
    assert_eq!(status, 200, "{text}");
    let runs = runs(&setup);
    assert_eq!(runs.len(), 2);
    // A new model server: a new process and key.
    assert_ne!(runs[0].pid, runs[1].pid);
    assert_ne!(runs[0].api_key, runs[1].api_key);
    let now = entries(&setup.home);
    assert_eq!(now.len(), 1);
    assert_eq!(now[0]["pid"], json!(runs[1].pid));
    wait_for_list(&found, &[NAME]);
    finish(setup, gateway);
}

#[test]
fn s1_17_s1_18_a_restart_that_fails_is_a_failed_load_and_the_model_stays_failed() {
    let setup = setup(
        "a_dead_models_restart_fails",
        &dies_then(Start {
            crash_at_start: Some(4),
            ..Start::default()
        }),
        &[(NAME, "")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    wait_for_list(&found, &[]);
    let (status, text) = ask(&found);
    assert_eq!(status, 502, "{text}");
    assert!(text.contains("model_load_failed"), "{text}");
    assert!(text.contains("llama-server exited during load"), "{text}");
    wait_for_runs(&setup, 2);
    assert_eq!(get(&found, "/v1/models")["data"], json!([]));
    wait_for_entries(&setup.home, 0);
    finish(setup, gateway);
}

#[test]
fn s1_19_s1_17_a_restart_whose_request_goes_away_is_abandoned() {
    let setup = setup(
        "a_restart_nobody_waits_for",
        &dies_then(Start {
            load_until_released: true,
            ..Start::default()
        }),
        &[(NAME, "")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    wait_for_list(&found, &[]);
    let body = json!({
        "model": NAME,
        "messages": [{"role": "user", "content": "Say hello."}],
    });
    let asking = send_post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &body.to_string(),
    )
    .unwrap();
    let port = wait_for_runs(&setup, 2)[1].args.port.unwrap();
    wait_until("the restart loading", || {
        (get(&found, "/admin/status")["loading_models"] == json!([NAME])).then_some(())
    });
    wait_for_entries(&setup.home, 1);
    // The caller goes away before the load ends.
    drop(asking);
    wait_until("the restart abandoned", || {
        (get(&found, "/admin/status")["loading_models"] == json!([])).then_some(())
    });
    wait_until_closed(port, Duration::from_secs(10));
    wait_for_entries(&setup.home, 0);
    let progress = get(&found, &format!("/admin/load-progress?model={NAME}"));
    assert_eq!(progress["phase"], json!("unloaded"), "{progress}");
    assert_eq!(progress["bytes_loaded"], json!(0), "{progress}");
    finish(setup, gateway);
}

#[test]
fn s1_13_s1_17_a_request_whose_connection_broke_after_it_was_sent_is_not_sent_again() {
    let control = Control {
        starts: vec![
            Start {
                reply: Reply {
                    crash_after_chunks: Some(0),
                    ..Reply::default()
                },
                ..Start::default()
            },
            Start::default(),
        ],
        ..Control::default()
    };
    let setup = setup("a_broken_connection", &control, &[(NAME, "")], "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (status, text) = ask(&found);
    assert_eq!(status, 502, "{text}");
    assert!(text.contains("upstream_transport"), "{text}");
    // Received once, by the one model server: neither sent again nor
    // restarted for this request.
    assert_eq!(chats(&setup), 1);
    assert_eq!(runs(&setup).len(), 1);
    // The next request starts it again (S-1.17).
    let (status, text) = ask(&found);
    assert_eq!(status, 200, "{text}");
    assert_eq!(runs(&setup).len(), 2);
    assert_eq!(chats(&setup), 2);
    finish(setup, gateway);
}

/// How many chats the fake model servers received.
fn chats(setup: &super::tests::Setup) -> usize {
    gateway_fakes::llama::requests(&setup.state)
        .unwrap()
        .iter()
        .filter(|request| request.path() == "/v1/chat/completions")
        .count()
}
