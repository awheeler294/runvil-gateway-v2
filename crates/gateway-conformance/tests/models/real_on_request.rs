//! Feature 11's real-model check (milestone 24.8): requests that load the
//! model they name (S-10.2), the early stream's keep-alives (S-8.2), models
//! side by side and the least recently used giving way (S-10.11), the
//! progress text (S-10.23), `validate-model` (S-9.20) and `/admin/status`
//! on real files, and the true idle wait with real saved conversations
//! (S-10.14 to S-10.21).
//!
//! It needs three GGUF files: the suite's `RUNVIL_GATEWAY_TEST_GGUF` is the
//! first, and the other two are copies of it named by
//! `RUNVIL_GATEWAY_TEST_GGUF_B` and `RUNVIL_GATEWAY_TEST_GGUF_C` (no second
//! download). Without them it passes quietly.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
use gateway_conformance::events::EventStream;
use gateway_conformance::http::{post, request};
use gateway_conformance::{GatewayCommand, NO_HF, TestHome};
use serde_json::{Value, json};

use super::super::tests::{slots_dir, toml_path, wait_until_closed};
use super::{program_and_model, server_logs};

/// How long one step may take.
const LIMIT: Duration = Duration::from_secs(600);

/// The three models' names.
const NAMES: [&str; 3] = ["real-a", "real-b", "real-c"];

/// The three files, or `None` (and a note) when the variables are not set.
fn files() -> Option<(PathBuf, [PathBuf; 3])> {
    let (program, first) = program_and_model()?;
    let other = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let (Some(second), Some(third)) = (
        other("RUNVIL_GATEWAY_TEST_GGUF_B"),
        other("RUNVIL_GATEWAY_TEST_GGUF_C"),
    ) else {
        eprintln!("skipped: set RUNVIL_GATEWAY_TEST_GGUF_B and _C (copies of the model)");
        return None;
    };
    Some((program, [first, second, third]))
}

fn get(found: &Discovery, path: &str) -> Value {
    request(found.port, "GET", path, &[&found.bearer()])
        .unwrap()
        .json()
        .unwrap()
}

fn call(found: &Discovery, path: &str, body: &Value) -> (u16, Value) {
    let answer = post(found.port, path, &[&found.bearer()], &body.to_string()).unwrap();
    let status = answer.status;
    (status, answer.json().unwrap_or(Value::Null))
}

fn chat_body(model: &str, stream: bool) -> Value {
    json!({"model": model, "stream": stream, "max_tokens": 24, "chat_template_kwargs": {"enable_thinking": false},
        "messages": [{"role": "user", "content": "Name three colours."}]})
}

/// The ready models' names in `/v1/models`, sorted.
fn listed(found: &Discovery) -> Vec<String> {
    let mut names: Vec<String> = get(found, "/v1/models")["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

/// The summary the progress stream starts with.
fn summary(found: &Discovery) -> Value {
    let mut stream = EventStream::open(found.port, "/admin/progress", &[&found.bearer()]).unwrap();
    loop {
        let block = stream
            .next_block(Duration::from_secs(10))
            .unwrap()
            .expect("the stream ended");
        if let Some(json) = block.strip_prefix("data: ") {
            return serde_json::from_str(json.trim()).unwrap();
        }
    }
}

fn state(found: &Discovery, name: &str) -> String {
    let entry = get(found, &format!("/admin/status?model={name}"));
    entry["state"].as_str().unwrap().to_owned()
}

fn saves(home: &TestHome) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(slots_dir(home))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("resume-"))
        .collect();
    names.sort();
    names
}

fn wait_for<T>(what: &str, home: &TestHome, mut check: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(
            started.elapsed() < LIMIT,
            "never: {what}\n{}",
            server_logs(home)
        );
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one real run in order: each step needs the one before"
)]
fn s10_2_s8_2_s10_11_s10_14_s10_18_s10_19_s10_23_s9_20_real_requests_load_models_make_room_and_idle_unload_saves_and_restores()
 {
    let Some((program, paths)) = files() else {
        return;
    };
    let home = TestHome::new("real_on_request").unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let mut text = format!(
        "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"real-test-key\"\n\n\
         [hf]\nbase_url = \"{NO_HF}\"\n\n[timeouts]\nkeepalive_seconds = 1\n\n\
         [local]\nload_on_request = true\nmax_loaded_models = 2\nidle_unload_seconds = 60\n\
         idle_unload_save_slots = true\n"
    );
    for (name, path) in NAMES.iter().zip(&paths) {
        write!(
            text,
            "\n[[local_model]]\nname = \"{name}\"\nsource = \"{}\"\ncontext = 4096\n\
             cache_type_k = \"q8_0\"\ncache_type_v = \"q8_0\"\n",
            toml_path(path)
        )
        .unwrap();
    }
    fs::write(&settings, text).unwrap();
    let command = GatewayCommand::new(&home).env("RUNVIL_LLAMA_SERVER", &program);
    let (gateway, found) = start_live(&home, command).unwrap();
    let begun = Instant::now();

    // No profile: nothing loads; every model is unloaded and listed nowhere.
    assert_eq!(listed(&found), Vec::<String>::new());
    for name in NAMES {
        assert_eq!(state(&found, name), "unloaded");
    }
    assert_eq!(summary(&found), json!({"busy": false, "text": ""}));

    // Step 1: a streamed request naming an unloaded model loads it, with
    // keep-alives while it starts, and is answered (S-10.2, S-8.2); the
    // progress text shows the load's percent and ends idle (S-10.23).
    let t = Instant::now();
    let reader = std::thread::spawn({
        let (port, key) = (found.port, found.bearer());
        move || {
            let body = chat_body(NAMES[0], true).to_string();
            let mut stream =
                EventStream::post(port, "/v1/chat/completions", &[&key], &body).unwrap();
            let status = stream.head().status;
            let mut blocks = Vec::new();
            while let Some(block) = stream.next_block(Duration::from_secs(120)).unwrap() {
                blocks.push(block);
            }
            (status, blocks)
        }
    });
    let mut texts = Vec::new();
    while !reader.is_finished() {
        let now = summary(&found);
        let words = now["text"].as_str().unwrap().to_owned();
        assert_eq!(now["busy"], json!(!words.is_empty()), "{now}");
        if texts.last() != Some(&words) {
            texts.push(words);
        }
        assert!(t.elapsed() < LIMIT, "{}", server_logs(&home));
        std::thread::sleep(Duration::from_millis(50));
    }
    let (status, blocks) = reader.join().unwrap();
    eprintln!(
        "step 1: streamed load+answer {:?}; progress texts {texts:?}",
        t.elapsed()
    );
    assert_eq!(status, 200);
    assert!(blocks.iter().any(|b| b == ": keep-alive"), "{blocks:?}");
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with(&format!("Starting {}", NAMES[0]))),
        "{texts:?}"
    );
    assert_eq!(summary(&found), json!({"busy": false, "text": ""}));
    assert_eq!(listed(&found), [NAMES[0]]);
    let entry = get(&found, &format!("/admin/status?model={}", NAMES[0]));
    assert_eq!(
        (&entry["state"], &entry["in_progress"]),
        (&json!("ready"), &json!(0))
    );
    let status = get(&found, "/admin/status");
    assert_eq!(status["loaded"], json!([NAMES[0]]), "{status}");

    // Step 2: a plain request loads a second model beside the first.
    let t = Instant::now();
    let (code, answer) = call(&found, "/v1/chat/completions", &chat_body(NAMES[1], false));
    eprintln!("step 2: plain load+answer {:?}", t.elapsed());
    assert_eq!(code, 200, "{answer}\n{}", server_logs(&home));
    assert_eq!(listed(&found), [NAMES[0], NAMES[1]]);
    // The first is used again, so the second is the least recently used.
    let (code, _) = call(&found, "/v1/chat/completions", &chat_body(NAMES[0], false));
    assert_eq!(code, 200);

    // Step 3: validate-model on the third says whom it would unload, and
    // changes nothing; a request for it then unloads exactly that one.
    let (code, valid) = call(&found, "/admin/validate-model", &json!({"model": NAMES[2]}));
    assert_eq!(code, 200, "{valid}");
    assert_eq!(valid["valid"], json!(true), "{valid}");
    assert_eq!(valid["gguf"], json!(true), "{valid}");
    assert_eq!(valid["would_unload"], json!([NAMES[1]]), "{valid}");
    assert_eq!(valid["busy"], json!(false), "{valid}");
    assert_eq!(listed(&found), [NAMES[0], NAMES[1]]);
    let (code, answer) = call(&found, "/v1/chat/completions", &chat_body(NAMES[2], false));
    assert_eq!(code, 200, "{answer}\n{}", server_logs(&home));
    assert_eq!(listed(&found), [NAMES[0], NAMES[2]]);
    assert_eq!(state(&found, NAMES[1]), "unloaded");
    let (_, valid) = call(&found, "/admin/validate-model", &json!({"model": NAMES[1]}));
    assert_eq!(valid["would_unload"], json!([NAMES[0]]), "{valid}");
    eprintln!("steps 1 to 3 done at {:?}", begun.elapsed());

    // Step 4: the true idle wait. Both models unload by themselves after
    // 60 s idle; their conversations are saved by the real model server.
    let idle = Instant::now();
    wait_for("both models unload when idle", &home, || {
        listed(&found).is_empty().then_some(())
    });
    let waited = idle.elapsed();
    eprintln!("step 4: idle unload after {waited:?}");
    assert!(waited >= Duration::from_secs(40), "{waited:?}");
    let log = fs::read_to_string(log_path(&home)).unwrap();
    assert!(log.contains("s idle"), "{log}");
    let kept = saves(&home);
    eprintln!("saved files: {kept:?}");
    assert!(!kept.is_empty(), "no saved conversation\n{log}");
    for name in [NAMES[0], NAMES[2]] {
        assert_eq!(state(&found, name), "unloaded");
    }

    // The next request loads the model again and the saved file is taken
    // (restored if it is that model's) and deleted (S-10.19).
    let mut restored = 0;
    for name in [NAMES[2], NAMES[0]] {
        let (code, answer) = call(&found, "/v1/chat/completions", &chat_body(name, false));
        assert_eq!(code, 200, "{answer}\n{}", server_logs(&home));
        assert!(saves(&home).is_empty(), "{:?}", saves(&home));
        if server_logs(&home).contains("restor") {
            restored += 1;
        }
    }
    eprintln!("model server logs mentioning a restore: {restored}");
    assert_eq!(listed(&found), [NAMES[0], NAMES[2]]);
    eprintln!("whole check {:?}", begun.elapsed());

    let ports: Vec<u16> = server_logs(&home)
        .lines()
        .filter_map(|line| line.strip_prefix("--- llama-"))
        .filter_map(|name| name.strip_suffix(".log")?.rsplit('-').next()?.parse().ok())
        .collect();
    gateway.kill().unwrap();
    for port in ports {
        wait_until_closed(port, Duration::from_secs(30));
    }
    home.remove().unwrap();
}
