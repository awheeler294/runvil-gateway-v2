//! A request loads the model it names (milestone 24.4, feature 11): with
//! `[local] load_on_request` on, a request on a model route naming a model
//! that is not ready loads it, waits and is answered (S-10.2); requests
//! share one load (S-10.4) and count as in progress meanwhile (S-10.10);
//! the refusals of S-10.3 by what started the load; a request that fails
//! its checks loads nothing (S-5.1).

use std::thread;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::http::send_post;
use gateway_fakes::llama::{self, Control, Start};
use serde_json::{Value, json};

use super::loads::{call, load, send, with_other};
use super::room::local;
use super::tests::{
    NAME, Setup, finish, get, launch, runs, wait_for_list, wait_for_runs, wait_until,
};

/// The model outside the profile (`with_other`'s).
const OTHER: &str = "other";

/// A start that stays loading until the test releases it.
pub(super) fn held() -> Start {
    Start {
        load_until_released: true,
        ..Start::default()
    }
}

/// `POST path` with `body` and the key: the status and the JSON body.
pub(super) fn post_json(found: &Discovery, path: &str, body: &Value) -> (u16, Value) {
    let answer = send(found, path, &[&found.bearer()], &body.to_string());
    (answer.status, answer.json().unwrap_or(Value::Null))
}

/// A chat to `model`: the status and the body.
fn ask(found: &Discovery, model: &str) -> (u16, Value) {
    let body = json!({"model": model, "messages": [{"role": "user", "content": "hi"}]});
    post_json(found, "/v1/chat/completions", &body)
}

/// A home with `NAME` loaded at start, `OTHER` beside it, and the fake told
/// `starts`; `lines` under `[local]`.
pub(super) fn home(test: &str, starts: Vec<Start>, lines: &str) -> Setup {
    let control = Control {
        starts,
        ..Control::default()
    };
    let setup = with_other(test, &control, &[(NAME, "")]);
    local(&setup, lines);
    setup
}

/// `text` added to the settings file (a section of its own).
pub(super) fn append(setup: &Setup, text: &str) {
    let settings = settings_path(&setup.home);
    let mut all = std::fs::read_to_string(&settings).unwrap();
    all.push_str(text);
    std::fs::write(&settings, all).unwrap();
}

/// `OTHER`'s requests in progress, from `GET /admin/status`.
fn in_progress(found: &Discovery) -> u64 {
    get(found, "/admin/status?model=other")["in_progress"]
        .as_u64()
        .unwrap()
}

#[test]
fn s10_2_s10_11_a_request_naming_an_unloaded_model_loads_it_and_is_answered() {
    let setup = home("on_request_pays", vec![], "load_on_request = true");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (status, body) = ask(&found, OTHER);
    assert_eq!(status, 200, "{body}");
    assert_eq!(runs(&setup).len(), 2);
    // It counted as keeping the others, which the limit of one allows only
    // by the least recently used giving way (S-10.11).
    wait_for_list(&found, &[OTHER]);
    finish(setup, gateway);
}

#[test]
fn s10_2_s4_10_the_other_model_routes_load_too() {
    let setup = home(
        "on_request_other_routes",
        vec![],
        "load_on_request = true\nmax_loaded_models = 0",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (status, body) = post_json(
        &found,
        "/tokenize",
        &json!({"model": OTHER, "content": "abc"}),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(runs(&setup).len(), 2);
    wait_for_list(&found, &[NAME, OTHER]);
    finish(setup, gateway);
}

#[test]
fn s10_4_s10_10_requests_share_one_load_and_count_as_in_progress_while_they_wait() {
    let setup = home(
        "on_request_share",
        vec![Start::default(), held()],
        "load_on_request = true\nmax_loaded_models = 0",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let callers: Vec<_> = (0..2)
        .map(|_| {
            let caller = found.clone();
            thread::spawn(move || ask(&caller, OTHER).0)
        })
        .collect();
    wait_for_runs(&setup, 2);
    wait_until("both requests counted while the load runs", || {
        (in_progress(&found) == 2).then_some(())
    });
    llama::release_load(&setup.state).unwrap();
    for caller in callers {
        assert_eq!(caller.join().unwrap(), 200);
    }
    assert_eq!(runs(&setup).len(), 2, "one load served both");
    finish(setup, gateway);
}

#[test]
fn s10_4_s10_9_a_load_that_fails_gives_each_waiter_a_fresh_load() {
    let crash = Start {
        crash_at_start: Some(4),
        ..Start::default()
    };
    let setup = home(
        "on_request_fresh",
        vec![Start::default(), crash, Start::default()],
        "load_on_request = true\nmax_loaded_models = 0",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let callers: Vec<_> = (0..2)
        .map(|_| {
            let caller = found.clone();
            thread::spawn(move || ask(&caller, OTHER).0)
        })
        .collect();
    let mut statuses: Vec<u16> = callers.into_iter().map(|c| c.join().unwrap()).collect();
    statuses.sort_unstable();
    // The request that began the failed load is told; the other loads afresh.
    assert_eq!(statuses, vec![200, 502]);
    assert_eq!(runs(&setup).len(), 3);
    finish(setup, gateway);
}

#[test]
fn s10_3_s10_2_a_load_a_route_started_is_waited_for_when_the_setting_is_on() {
    let setup = home(
        "on_request_route_load",
        vec![Start::default(), held()],
        "load_on_request = true\nmax_loaded_models = 0",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let caller = found.clone();
    let loading = thread::spawn(move || load(&caller, OTHER).0);
    wait_for_runs(&setup, 2);
    let caller = found.clone();
    let asking = thread::spawn(move || ask(&caller, OTHER).0);
    wait_until("the request waiting", || {
        (in_progress(&found) == 1).then_some(())
    });
    llama::release_load(&setup.state).unwrap();
    assert_eq!(loading.join().unwrap(), 200);
    assert_eq!(asking.join().unwrap(), 200);
    assert_eq!(runs(&setup).len(), 2);
    finish(setup, gateway);
}

#[test]
fn s10_3_a_start_up_load_is_refused_whatever_load_on_request_says() {
    let setup = home(
        "on_request_start_up",
        vec![held()],
        "load_on_request = true",
    );
    let (gateway, found) = launch(&setup);
    wait_for_runs(&setup, 1);
    let (status, body) = ask(&found, NAME);
    assert_eq!(status, 503, "{body}");
    assert_eq!(body["error"]["code"], "model_loading");
    // The model the profile has not reached is not loaded by a request.
    assert_eq!(runs(&setup).len(), 1);
    llama::release_load(&setup.state).unwrap();
    wait_for_list(&found, &[NAME]);
    finish(setup, gateway);
}

#[test]
fn s10_3_with_load_on_request_off_an_unloaded_model_is_refused_and_nothing_starts() {
    let setup = home("on_request_off", vec![], "load_on_request = false");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (status, body) = ask(&found, OTHER);
    assert_eq!(
        (status, &body["error"]["code"]),
        (503, &json!("model_not_loaded"))
    );
    assert_eq!(runs(&setup).len(), 1);
    finish(setup, gateway);
}

#[test]
fn s10_2_a_request_that_fails_the_checks_made_so_far_loads_nothing() {
    let setup = home("on_request_checks", vec![], "load_on_request = true");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (status, body) = post_json(
        &found,
        "/v1/chat/completions",
        &json!({"model": OTHER, "n": 0}),
    );
    assert_eq!(status, 400, "{body}");
    assert_eq!(runs(&setup).len(), 1);
    // The route's own load is still unaffected.
    let (status, _) = call(&found, "/admin/load-model", &json!({"model": OTHER}));
    assert_eq!(status, 200);
    finish(setup, gateway);
}

#[test]
fn s8_5_s10_2_s1_19_a_load_that_outlasts_the_first_word_limit_is_a_504_and_is_abandoned() {
    let setup = home(
        "on_request_first_word",
        vec![Start::default(), held()],
        "load_on_request = true
max_loaded_models = 0",
    );
    append(
        &setup,
        "
[timeouts]
first_token_seconds = 1
",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    // The fake's start stays loading until released: the limit runs out.
    let (status, body) = ask(&found, OTHER);
    assert_eq!(status, 504, "{body}");
    assert_eq!(body["error"]["code"], "first_token_timeout");
    assert_eq!(body["error"]["message"], "no reply within 1 s");
    // Nobody else waits, so the load is abandoned (S-1.19).
    wait_until("the load abandoned", || {
        (get(&found, "/admin/status?model=other")["state"] == "unloaded").then_some(())
    });
    assert_eq!(in_progress(&found), 0);
    llama::release_load(&setup.state).unwrap();
    wait_for_list(&found, &[NAME]);
    finish(setup, gateway);
}

#[test]
fn s10_2_s10_11_a_second_model_asked_for_while_the_first_loads_is_refused_busy() {
    let setup = home(
        "on_request_two_models",
        vec![Start::default(), held(), Start::default()],
        "load_on_request = true",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let caller = found.clone();
    let first = thread::spawn(move || ask(&caller, OTHER).0);
    wait_for_runs(&setup, 2);
    // The limit is one and the model loading holds it: NAME, given way
    // for it, cannot come back, and nothing is unloaded to let it.
    let answer = send(
        &found,
        "/v1/chat/completions",
        &[&found.bearer()],
        &json!({"model": NAME, "messages": [{"role": "user", "content": "hi"}]}).to_string(),
    );
    assert_eq!(answer.status, 503, "{}", answer.text());
    assert_eq!(answer.header("retry-after"), Some("5"));
    assert_eq!(answer.json().unwrap()["error"]["code"], "model_busy");
    assert_eq!(runs(&setup).len(), 2);
    llama::release_load(&setup.state).unwrap();
    assert_eq!(first.join().unwrap(), 200);
    wait_for_list(&found, &[OTHER]);
    finish(setup, gateway);
}

#[test]
fn s1_19_s10_4_a_caller_that_goes_away_mid_load_leaves_the_waiter_a_fresh_load() {
    let setup = home(
        "on_request_dropped",
        vec![Start::default(), held(), Start::default()],
        "load_on_request = true
max_loaded_models = 0",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let body = json!({"model": OTHER, "messages": [{"role": "user", "content": "hi"}]}).to_string();
    let beginner = send_post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &body,
    )
    .unwrap();
    wait_for_runs(&setup, 2);
    let caller = found.clone();
    let waiter = thread::spawn(move || ask(&caller, OTHER).0);
    wait_until("both requests counted", || {
        (in_progress(&found) == 2).then_some(())
    });
    // The request that began the load goes away: that load is abandoned
    // and the one still waiting starts a fresh one (S-1.19).
    drop(beginner);
    assert_eq!(waiter.join().unwrap(), 200);
    assert_eq!(runs(&setup).len(), 3);
    wait_for_list(&found, &[NAME, OTHER]);
    finish(setup, gateway);
}
