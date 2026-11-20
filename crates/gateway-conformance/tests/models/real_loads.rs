//! A real model unloaded and loaded again through the load routes (S-10.5,
//! S-10.8, S-10.22), as the owner will in Workshop at the end of sprint 5:
//! it leaves Workshop's model list and comes back, its model server stopped
//! and started again, with its load's bytes measured from the model
//! server's memory (S-1.11).

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::http::{post, request};
use serde_json::{Value, json};

use super::super::tests::{listening, wait_until_closed};
use super::{CONTEXT, NAME, server_logs, start};

/// How long the reload may take.
const LOAD_LIMIT: Duration = Duration::from_secs(600);

#[test]
fn s10_5_s10_8_s10_22_s1_11_a_real_model_unloads_and_loads_again() {
    let Some(model) = start("real_unload_and_load", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    let key = found.bearer();
    let body = format!("{{\"model\": \"{NAME}\"}}");
    let list = || -> Value {
        request(found.port, "GET", "/v1/models", &[&key])
            .unwrap()
            .json()
            .unwrap()
    };
    let progress = || -> Value {
        request(
            found.port,
            "GET",
            &format!("/admin/load-progress?model={NAME}"),
            &[&key],
        )
        .unwrap()
        .json()
        .unwrap()
    };
    let before = progress();
    assert_eq!(before["phase"], "ready", "{before}");
    let gguf = std::env::var_os("RUNVIL_GATEWAY_TEST_GGUF").unwrap();
    let size = fs::metadata(gguf).unwrap().len();
    assert_eq!(before["bytes_total"], size, "{before}");

    let unloaded = post(found.port, "/admin/unload-model", &[&key], &body).unwrap();
    assert_eq!(unloaded.status, 200, "{}", unloaded.text());
    assert_eq!(unloaded.json().unwrap()["was_loaded"], true);
    assert_eq!(list(), json!({"object": "list", "data": []}));

    let port = found.port;
    let loading = std::thread::spawn({
        let (key, body) = (key.clone(), body.clone());
        move || post(port, "/admin/load-model", &[&key], &body).unwrap()
    });
    // The load's bytes, measured from the model server's memory while it
    // starts (S-1.11), are seen growing when the start is slow enough.
    let started = Instant::now();
    let mut seen = Vec::new();
    while !loading.is_finished() {
        let now = progress();
        if now["phase"] == "loading" {
            seen.push(now["bytes_loaded"].as_u64().unwrap_or_default());
        }
        assert!(
            started.elapsed() < LOAD_LIMIT,
            "{}",
            server_logs(&model.home)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    eprintln!("bytes loaded while loading: {seen:?}");
    let loaded = loading.join().unwrap();
    assert_eq!(
        loaded.status,
        200,
        "{}\n{}",
        loaded.text(),
        server_logs(&model.home)
    );
    let loaded = loaded.json().unwrap();
    assert_eq!(loaded["evicted"], json!([]), "{loaded}");
    assert_eq!(loaded["context"], CONTEXT, "{loaded}");
    assert_eq!(list()["data"][0]["id"], NAME);
    let after = progress();
    assert_eq!(
        (&after["phase"], &after["fraction"], &after["bytes_loaded"]),
        (&json!("ready"), &json!(1.0), &json!(size)),
        "{after}"
    );

    // Stops with the Gateway: both model servers' ports end up closed.
    let logs: Vec<u16> = server_logs(&model.home)
        .lines()
        .filter_map(|line| line.strip_prefix("--- llama-"))
        .filter_map(|name| name.strip_suffix(".log")?.rsplit('-').next()?.parse().ok())
        .collect();
    assert_eq!(logs.len(), 2, "{logs:?}");
    model.gateway.kill().unwrap();
    for port in logs {
        wait_until_closed(port, Duration::from_secs(30));
        assert!(!listening(port));
    }
    model.home.remove().unwrap();
}
