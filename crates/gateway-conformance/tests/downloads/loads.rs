//! Downloads and loads of the same repo (S-18.21), a load's own row in the
//! download list (S-18.16), and a downloaded model loaded while the Gateway
//! runs, in the model list and the progress stream (S-10.4, C-7.4).

use std::time::{Duration, Instant};

use gateway_conformance::events::EventStream;
use gateway_conformance::http::{post, request, send_post};
use gateway_fakes::hf::{FileOptions, HfConfig};
use gateway_fakes::llama::{self, Control, Start};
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

/// Reads `/admin/progress` until a `data:` block satisfies `done`; its JSON.
fn wait_progress(events: &mut EventStream, done: impl Fn(&Value) -> bool) -> Value {
    let started = Instant::now();
    loop {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "no such progress"
        );
        let block = events
            .next_block(Duration::from_secs(30))
            .unwrap()
            .expect("the progress stream ended");
        if let Some(text) = block.strip_prefix("data: ") {
            let event: Value = serde_json::from_str(text).unwrap();
            if done(&event) {
                return event;
            }
        }
    }
}

#[test]
fn s10_4_c7_4_s10_23_s9_1_a_downloaded_model_once_loaded_is_listed_and_shown_at_once() {
    // Old bug runvil-workshop#17 (ISSUES-SURVEY.md): a model downloaded
    // through the Gateway and running did not appear in Workshop's model
    // menu without a restart.
    let setup = setup(
        "s10_4_a_downloaded_model_once_loaded",
        50_000,
        &HfConfig::default(),
        "",
    );
    let found = &setup.found;
    let key = found.bearer();
    let answer = start(found, &[&key], &json!({"source": MODEL}));
    assert_eq!(answer.status, 202, "{}", answer.text());
    let done = wait_for(found, 1, |row| row["status"] != json!("running"));
    assert_eq!(done["status"], "done", "{done}");
    // The model server's load is held until the test lets it go.
    let state = setup.home.root().join("llama-state");
    let held = Start {
        load_until_released: true,
        ..Start::default()
    };
    llama::write_control(&state, &Control::every_start(held)).unwrap();
    let mut events = EventStream::open(found.port, "/admin/progress", &[&key]).unwrap();
    assert_eq!(events.head().status, 200);
    wait_progress(&mut events, |_| true);
    // Two loads of it at once share one load (S-10.4).
    let body = json!({"model": MODEL}).to_string();
    let mut first = send_post(found.port, "/admin/load-model", &[&key], &body).unwrap();
    let mut second = send_post(found.port, "/admin/load-model", &[&key], &body).unwrap();
    let busy = wait_progress(&mut events, |event| event["busy"] == json!(true));
    let text = busy["text"].as_str().unwrap();
    assert!(text.starts_with("Starting "), "{busy}");
    let models = |found: &gateway_conformance::discovery::Discovery| -> Vec<String> {
        let answer = request(found.port, "GET", "/v1/models", &[&found.bearer()]).unwrap();
        answer.json().unwrap()["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["id"].as_str().unwrap().to_owned())
            .collect()
    };
    assert!(models(found).is_empty());
    llama::release_load(&state).unwrap();
    for connection in [&mut first, &mut second] {
        let answer = connection.read_response().unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        let loaded = answer.json().unwrap();
        assert_eq!(loaded["status"], "loaded", "{loaded}");
        assert_eq!(loaded["model"], MODEL, "{loaded}");
        // Listed as soon as the load answers, without a restart.
        assert_eq!(models(found), [MODEL], "{loaded}");
    }
    let started: Vec<_> = llama::runs(&state)
        .unwrap()
        .into_iter()
        .filter(|run| run.start.is_some())
        .collect();
    assert_eq!(started.len(), 1, "{started:?}");
    let status = request(found.port, "GET", "/admin/status", &[&key]).unwrap();
    assert_eq!(status.json().unwrap()["models"], json!([MODEL]));
    // The progress stream says the load has ended (S-10.23).
    wait_progress(&mut events, |event| {
        *event == json!({"busy": false, "text": ""})
    });
    drop(events);
    finish(setup);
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
