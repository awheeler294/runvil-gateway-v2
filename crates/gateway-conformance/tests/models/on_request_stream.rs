//! A streamed request that waits for the load of the model it names gets
//! the early stream with keep-alives at once (S-10.2, S-8.2), and its
//! failures are the route's own error event (S-8.5, S-8.7); a request whose
//! load needs a download is not turned into a stream (S-8.2's exception).

use std::time::Duration;

use gateway_conformance::events::EventStream;
use gateway_fakes::llama;
use serde_json::{Value, json};

use super::on_request::{append, held, home};
use super::tests::{NAME, finish, launch, runs, wait_for_list, wait_until};

/// A start and a read may take this long.
const READ: Duration = Duration::from_secs(10);

/// The model the profile does not load.
const OTHER: &str = "other";

/// Opens a streamed `POST path` with `body` and the key.
fn open(
    found: &gateway_conformance::discovery::Discovery,
    path: &str,
    body: &Value,
) -> EventStream {
    EventStream::post(found.port, path, &[&found.bearer()], &body.to_string()).unwrap()
}

/// Every block of `stream` until it ends.
fn rest(stream: &mut EventStream) -> Vec<String> {
    let mut all = Vec::new();
    while let Some(block) = stream.next_block(READ).unwrap() {
        all.push(block);
    }
    all
}

/// The settings every test here has: the request loads, one second between
/// keep-alives, and `first_word` seconds for the first word.
fn timeouts(first_word: u32) -> String {
    format!("\n[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = {first_word}\n")
}

#[test]
fn s10_2_s8_2_a_streamed_request_waiting_for_its_load_gets_the_stream_with_keep_alives() {
    let setup = home(
        "on_request_stream",
        vec![llama::Start::default(), held()],
        "load_on_request = true\nmax_loaded_models = 0",
    );
    append(&setup, &timeouts(60));
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let body = json!({"model": OTHER, "stream": true,
        "messages": [{"role": "user", "content": "hi"}]});
    // The head came while the fake's start is still held.
    let mut stream = open(&found, "/v1/chat/completions", &body);
    let head = stream.head().clone();
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    assert_eq!(head.header("cache-control"), Some("no-cache"));
    for _ in 0..2 {
        assert_eq!(
            stream.next_block(READ).unwrap().as_deref(),
            Some(": keep-alive")
        );
    }
    assert_eq!(runs(&setup).len(), 2);
    llama::release_load(&setup.state).unwrap();
    let all = rest(&mut stream);
    let events: Vec<&String> = all.iter().filter(|b| *b != ": keep-alive").collect();
    assert!(events.len() >= 2, "{all:?}");
    assert!(events[0].starts_with("data: {"), "{all:?}");
    assert_eq!(events.last().map(|b| b.as_str()), Some("data: [DONE]"));
    finish(setup, gateway);
}

#[test]
fn s8_5_s10_2_s8_2_a_load_past_the_first_word_limit_is_the_routes_own_error_event() {
    let setup = home(
        "on_request_stream_limit",
        vec![llama::Start::default(), held(), held(), held()],
        "load_on_request = true\nmax_loaded_models = 0",
    );
    append(&setup, &timeouts(2));
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let messages = json!([{"role": "user", "content": "hi"}]);
    let chat = json!({"model": OTHER, "stream": true, "messages": messages});
    let mut stream = open(&found, "/v1/chat/completions", &chat);
    assert_eq!(stream.head().status, 200);
    let all = rest(&mut stream);
    let events: Vec<&String> = all.iter().filter(|b| *b != ": keep-alive").collect();
    assert!(all.len() > events.len(), "no keep-alive: {all:?}");
    assert_eq!(events.len(), 2, "{all:?}");
    let error: Value = serde_json::from_str(events[0].strip_prefix("data: ").unwrap()).unwrap();
    assert_eq!(error["error"]["code"], "first_token_timeout");
    assert_eq!(error["error"]["message"], "no reply within 2 s");
    assert_eq!(events[1], "data: [DONE]");
    // The wait was dropped, so the load nobody else waits for is abandoned.
    abandoned(&found);
    // Anthropic's error event.
    let anthropic = json!({"model": OTHER, "stream": true, "max_tokens": 8, "messages": messages});
    let mut stream = open(&found, "/v1/messages", &anthropic);
    let all = rest(&mut stream);
    let error = all.iter().find(|b| b.starts_with("event: error")).unwrap();
    assert!(error.contains("no reply within 2 s"), "{all:?}");
    abandoned(&found);
    // The Responses failure.
    let responses = json!({"model": OTHER, "stream": true, "input": "hi"});
    let mut stream = open(&found, "/v1/responses", &responses);
    let all = rest(&mut stream);
    let failed = all
        .iter()
        .find(|b| b.starts_with("event: response.failed"))
        .unwrap();
    assert!(failed.contains("first_token_timeout"), "{all:?}");
    abandoned(&found);
    llama::release_load(&setup.state).unwrap();
    finish(setup, gateway);
}

/// Waits until `OTHER`'s load has been abandoned.
fn abandoned(found: &gateway_conformance::discovery::Discovery) {
    wait_until("the load abandoned", || {
        (super::tests::get(found, "/admin/status?model=other")["state"] == "unloaded").then_some(())
    });
}

/// The messages of a streamed request to `OTHER` on each route.
fn routes() -> [(&'static str, Value); 3] {
    let messages = json!([{"role": "user", "content": "hi"}]);
    [
        (
            "/v1/chat/completions",
            json!({"model": OTHER, "stream": true, "messages": messages}),
        ),
        (
            "/v1/messages",
            json!({"model": OTHER, "stream": true, "max_tokens": 8, "messages": messages}),
        ),
        (
            "/v1/responses",
            json!({"model": OTHER, "stream": true, "input": "hi"}),
        ),
    ]
}

/// A streamed request on route `index` of [`routes`] waits for the load of
/// `OTHER` (kept held until released), then succeeds.
fn waits_then_succeeds(test: &str, index: usize) {
    let setup = home(
        test,
        vec![llama::Start::default(), held()],
        "load_on_request = true
max_loaded_models = 0",
    );
    append(&setup, &timeouts(60));
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (path, body) = &routes()[index];
    let mut stream = open(&found, path, body);
    assert_eq!(stream.head().status, 200, "{path}");
    assert_eq!(
        stream.next_block(READ).unwrap().as_deref(),
        Some(": keep-alive"),
        "{path}"
    );
    llama::release_load(&setup.state).unwrap();
    let all = rest(&mut stream);
    let events: Vec<&String> = all.iter().filter(|b| *b != ": keep-alive").collect();
    assert!(!events.is_empty(), "{path}: {all:?}");
    assert!(
        events
            .iter()
            .all(|b| !b.contains("event: error") && !b.contains("response.failed")),
        "{path}: {all:?}"
    );
    finish(setup, gateway);
}

#[test]
fn s10_2_s8_2_a_streamed_anthropic_request_waits_for_the_load_and_then_succeeds() {
    waits_then_succeeds("on_request_stream_anthropic", 1);
}

#[test]
fn s10_2_s8_2_a_streamed_responses_request_waits_for_the_load_and_then_succeeds() {
    waits_then_succeeds("on_request_stream_responses", 2);
}

#[test]
fn s10_3_s8_2_a_refusal_stays_before_the_stream_even_when_the_request_streams() {
    // The start-up profile's load: refused, not waited for.
    let setup = home(
        "on_request_stream_refused",
        vec![held()],
        "load_on_request = true",
    );
    let (gateway, found) = launch(&setup);
    super::tests::wait_for_runs(&setup, 1);
    for (path, mut body) in routes() {
        body["model"] = json!(NAME);
        let answer = super::loads::send(&found, path, &[&found.bearer()], &body.to_string());
        assert_eq!(answer.status, 503, "{path}: {}", answer.text());
        assert_eq!(answer.header("retry-after"), Some("5"), "{path}");
        assert_ne!(answer.header("content-type"), Some("text/event-stream"));
    }
    llama::release_load(&setup.state).unwrap();
    wait_for_list(&found, &[NAME]);
    finish(setup, gateway);
}

#[test]
fn s10_2_s8_2_s10_11_a_busy_refusal_stays_before_the_stream() {
    let setup = home(
        "on_request_stream_busy",
        vec![llama::Start::default(), held(), llama::Start::default()],
        "load_on_request = true",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let caller = found.clone();
    let first = std::thread::spawn(move || {
        super::on_request::post_json(
            &caller,
            "/v1/chat/completions",
            &json!({"model": OTHER, "messages": [{"role": "user", "content": "hi"}]}),
        )
        .0
    });
    super::tests::wait_for_runs(&setup, 2);
    // The limit is one and the model loading holds it.
    let body =
        json!({"model": NAME, "stream": true, "messages": [{"role": "user", "content": "hi"}]});
    let answer = super::loads::send(
        &found,
        "/v1/chat/completions",
        &[&found.bearer()],
        &body.to_string(),
    );
    assert_eq!(answer.status, 503, "{}", answer.text());
    assert_eq!(answer.header("retry-after"), Some("5"));
    assert_ne!(answer.header("content-type"), Some("text/event-stream"));
    assert_eq!(answer.json().unwrap()["error"]["code"], "model_busy");
    llama::release_load(&setup.state).unwrap();
    assert_eq!(first.join().unwrap(), 200);
    finish(setup, gateway);
}

#[test]
fn s1_19_s10_4_a_dropped_stream_that_only_joined_leaves_the_load_to_the_one_that_began_it() {
    let setup = home(
        "on_request_stream_joiner_gone",
        vec![llama::Start::default(), held()],
        "load_on_request = true\nmax_loaded_models = 0",
    );
    append(&setup, &timeouts(60));
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (path, body) = &routes()[0];
    let mut beginner = open(&found, path, body);
    super::tests::wait_for_runs(&setup, 2);
    let joiner = open(&found, path, body);
    wait_until("both counted", || {
        (super::tests::get(&found, "/admin/status?model=other")["in_progress"] == 2).then_some(())
    });
    drop(joiner);
    wait_until("one left", || {
        (super::tests::get(&found, "/admin/status?model=other")["in_progress"] == 1).then_some(())
    });
    llama::release_load(&setup.state).unwrap();
    let all = rest(&mut beginner);
    assert_eq!(all.last().map(String::as_str), Some("data: [DONE]"));
    assert_eq!(runs(&setup).len(), 2, "the load survived");
    finish(setup, gateway);
}

#[test]
fn s1_19_s10_4_a_dropped_stream_that_began_the_load_leaves_the_waiter_a_fresh_load() {
    let setup = home(
        "on_request_stream_beginner_gone",
        vec![llama::Start::default(), held(), llama::Start::default()],
        "load_on_request = true\nmax_loaded_models = 0",
    );
    append(&setup, &timeouts(60));
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (path, body) = &routes()[0];
    let beginner = open(&found, path, body);
    super::tests::wait_for_runs(&setup, 2);
    let mut waiter = open(&found, path, body);
    wait_until("both counted", || {
        (super::tests::get(&found, "/admin/status?model=other")["in_progress"] == 2).then_some(())
    });
    drop(beginner);
    let all = rest(&mut waiter);
    assert_eq!(
        all.last().map(String::as_str),
        Some("data: [DONE]"),
        "{all:?}"
    );
    assert_eq!(runs(&setup).len(), 3);
    finish(setup, gateway);
}
