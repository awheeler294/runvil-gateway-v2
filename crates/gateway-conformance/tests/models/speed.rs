//! Speed lines in the Gateway's log (milestone 17.6, feature 28, S-21.25),
//! checked from outside with the fake llama-server, whose `/metrics` counts
//! the tokens of the chats it answered: with `[local]
//! stats_interval_seconds = 1`, a chat to a ready model gives a
//! `model_speed` line, the readings carry the model server's key, never
//! show it in the log, and are never rows of the request monitor.

use gateway_conformance::http::{post, request};
use gateway_fakes::llama::{self, Reply};
use serde_json::json;

use super::chat::ready_model;
use super::tests::{NAME, finish, log, wait_for_log, wait_until};

#[test]
fn s21_25_speed_lines_for_a_loaded_model() {
    let reply = Reply {
        content: "one two three four five".to_owned(),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model(
        "s21_25_speed_lines",
        reply,
        "[local]\nstats_interval_seconds = 1\n",
    );
    // Readings while nothing moved write nothing; then one chat.
    wait_until("two readings of /metrics", || {
        let asked = llama::requests(&setup.state)
            .unwrap_or_default()
            .iter()
            .filter(|request| request.path() == "/metrics")
            .count();
        (asked >= 2).then_some(())
    });
    assert!(!log(&setup.home).contains("model_speed"));
    let body = json!({"model": NAME, "messages": [{"role": "user", "content": "Count."}]});
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer(), "Content-Type: application/json"],
        &body.to_string(),
    )
    .unwrap();
    assert_eq!(answer.status, 200);
    let text = wait_for_log(&setup.home, &format!("model_speed model={NAME} "));
    let line = text
        .lines()
        .find(|line| line.contains("model_speed"))
        .unwrap();
    assert!(line.contains(" INFO "), "{line}");
    assert!(line.contains(" generated_tokens_per_second="), "{line}");
    assert!(line.contains(" prompt_tokens_per_second="), "{line}");
    assert!(
        line.contains(" running=0 waiting=0 decode_calls_per_second="),
        "{line}"
    );
    // The readings carry the model server's key, which no log line shows.
    let requests = llama::requests(&setup.state).unwrap();
    let readings: Vec<_> = requests
        .iter()
        .filter(|request| request.path() == "/metrics")
        .collect();
    let key = readings[0]
        .header("authorization")
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap()
        .to_owned();
    assert!(
        readings.iter().all(
            |request| request.header("authorization") == Some(format!("Bearer {key}").as_str())
        )
    );
    assert!(!log(&setup.home).contains(&key));
    // The request monitor holds the one chat only (S-21.14).
    let signed = request(
        found.port,
        "GET",
        &format!("/auth?key={}", found.api_key),
        &[],
    )
    .unwrap();
    let cookie = format!(
        "Cookie: {}",
        signed
            .header("set-cookie")
            .unwrap()
            .split(';')
            .next()
            .unwrap()
    );
    let rows = request(
        found.port,
        "GET",
        "/admin/requests",
        &[cookie.as_str(), "Sec-Fetch-Site: same-origin"],
    )
    .unwrap();
    assert_eq!(rows.status, 200);
    let rows = rows.json().unwrap();
    let entries = rows["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{rows}");
    assert_eq!(entries[0]["route"], "/v1/chat/completions");
    finish(setup, gateway);
}
