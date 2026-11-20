//! Downloads and loads of the same repo (S-18.21), and a load's own row in
//! the download list (S-18.16).

use std::time::{Duration, Instant};

use gateway_conformance::http::{post, send_post};
use gateway_fakes::hf::{FileOptions, HfConfig};
use serde_json::{Value, json};

use super::tests::{FILE, MODEL, REPO, finish, refusal, rows, setup, start, wait_for};

/// A `[[local_model]]` named `mine` whose source is [`MODEL`].
const MINE: &str =
    "[[local_model]]\nname = \"mine\"\nsource = \"Qwen/Qwen3-4B-GGUF:Q4_K_M\"\ncontext = 4096\n";

/// Waits until `rows` satisfy `done`; the rows then.
fn wait_rows(
    found: &gateway_conformance::discovery::Discovery,
    done: impl Fn(&[Value]) -> bool,
) -> Vec<Value> {
    let started = Instant::now();
    loop {
        let listed = rows(found);
        if done(&listed) {
            return listed;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{listed:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn s18_21_s18_16_a_download_and_a_load_of_one_repo_never_run_together() {
    let mut config = HfConfig::default();
    for (file, rate) in [(FILE, 40_000), ("Qwen3-4B-Q8_0.gguf", 100)] {
        config.files.insert(
            format!("{REPO}/{file}"),
            FileOptions {
                bytes_per_second: Some(rate),
                ..FileOptions::default()
            },
        );
    }
    let setup = setup("s18_21_downloads_and_loads", 400_000, &config, MINE);
    let found = &setup.found;
    let key = found.bearer();
    // A load fetching its files has its own row (S-18.16).
    let mut loading = send_post(
        found.port,
        "/admin/load-model",
        &[&key],
        "{\"model\": \"mine\"}",
    )
    .unwrap();
    let listed = wait_rows(found, |rows| {
        rows.iter()
            .any(|row| row["started_by"] == "load" && row["bytes_done"].as_u64().unwrap_or(0) > 0)
    });
    let load = &listed[0];
    assert_eq!(load["id"], Value::Null);
    assert_eq!(load["source"], MODEL);
    assert_eq!(load["status"], "running");
    assert_eq!(load["model"], "mine");
    assert_eq!(load["error"], Value::Null);
    assert!(load["bytes_total"].as_u64().unwrap() >= 400_000, "{load}");
    // While it loads, no download of its repo, any version (S-18.21).
    let answer = start(
        found,
        &[&key],
        &json!({"source": "qwen/qwen3-4b-gguf:Q8_0"}),
    );
    assert_eq!(
        refusal(&answer),
        (
            409,
            "model_load_in_progress".to_owned(),
            "A model load for 'qwen/qwen3-4b-gguf' is in progress and may be downloading it. Wait for the load to finish (or cancel it), then start the download.".to_owned()
        )
    );
    // An unload cancels the load; its row goes.
    let answer = post(
        found.port,
        "/admin/unload-model",
        &[&key],
        "{\"model\": \"mine\"}",
    )
    .unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(loading.read_response().unwrap().status, 503);
    wait_rows(found, <[Value]>::is_empty);
    // While a job writes another version of the repo, a load of a version
    // not on the computer fails before fetching anything.
    let answer = start(
        found,
        &[&key],
        &json!({"source": "Qwen/Qwen3-4B-GGUF:Q8_0"}),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    wait_for(found, 1, |row| row["bytes_done"].as_u64().unwrap() > 0);
    let answer = post(
        found.port,
        "/admin/load-model",
        &[&key],
        "{\"model\": \"mine\"}",
    )
    .unwrap();
    assert_eq!(
        refusal(&answer),
        (
            502,
            "model_load_failed".to_owned(),
            "model \"mine\": 'Qwen/Qwen3-4B-GGUF' is currently being downloaded by the download manager".to_owned()
        )
    );
    // Only the job's row: the refused load fetched nothing.
    let listed = rows(found);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["id"], 1);
    finish(setup);
}
