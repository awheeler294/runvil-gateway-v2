//! The real-model suite (PLAN.md, milestones 2.3 and 3.3): the built
//! Gateway with a real llama-server and a real GGUF file behind it. This
//! file starts the model and checks it is listed with its context,
//! thinking and the options its build's help lists; the chats are in
//! `real_chat.rs`, feature 14's serving routes in `real_routes.rs`, the
//! Harness client's round in `real_harness.rs`, and a
//! first run on the real network in `real_downloads.rs` (its own switch).
//!
//! The tests run only in the real suite (`cargo nextest run --profile
//! real`), one at a time, and pass quietly unless both variables are set
//! on the test runner: `RUNVIL_GATEWAY_TEST_LLAMA_SERVER`, the llama-server
//! program to use, and `RUNVIL_GATEWAY_TEST_GGUF`, a Qwen3 GGUF file
//! (PLAN.md: the automated tests use `Qwen3-1.7B-Q4_K_M.gguf`). Nothing is
//! downloaded; each test has its own temporary home, removed afterwards.
//! The model's wording is free, so the tests check the shape of its
//! answers, not their text.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
use gateway_conformance::http::request;
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome};
use serde_json::Value;

use super::tests::{slots_dir, toml_path, wait_until_closed};

#[path = "real_chat.rs"]
mod chat;

#[path = "real_harness.rs"]
mod harness;

#[path = "real_on_request.rs"]
mod on_request;

#[path = "real_embeddings.rs"]
mod embeddings;

#[path = "real_loads.rs"]
mod loads;

#[path = "real_load_settings.rs"]
mod load_settings;

#[path = "real_downloads.rs"]
mod downloads;

#[path = "real_routes.rs"]
mod routes;

/// How long a real model may take to load.
const LOAD_LIMIT: Duration = Duration::from_secs(600);

/// The model's name in the test's settings.
pub(super) const NAME: &str = "qwen3-real";

/// The context the tests give the model: small, to keep memory low on a
/// 16 GB laptop whose graphics share it.
pub(super) const CONTEXT: u32 = 8192;

/// A Gateway serving the real model, ready.
///
/// Fields are dropped in order: the Gateway (and with it its model
/// server) stops before its home is removed, also when a test fails.
pub(super) struct RealModel {
    pub(super) gateway: RunningGateway,
    pub(super) found: Discovery,
    /// The model's entry in `/v1/models`.
    pub(super) entry: Value,
    pub(super) home: TestHome,
}

/// The program and the GGUF file named on the test runner, or `None` (and
/// a note) when they are not both set.
pub(super) fn program_and_model() -> Option<(PathBuf, PathBuf)> {
    let program = std::env::var_os("RUNVIL_GATEWAY_TEST_LLAMA_SERVER");
    let gguf = std::env::var_os("RUNVIL_GATEWAY_TEST_GGUF");
    let (Some(program), Some(gguf)) = (program, gguf) else {
        eprintln!(
            "skipped: set RUNVIL_GATEWAY_TEST_LLAMA_SERVER and RUNVIL_GATEWAY_TEST_GGUF to run it"
        );
        return None;
    };
    let gguf = PathBuf::from(gguf);
    assert!(gguf.is_file(), "no GGUF file at {}", gguf.display());
    Some((PathBuf::from(program), gguf))
}

/// A Gateway started on the real model's settings, not yet waited for.
///
/// Fields are dropped in order, as [`RealModel`]'s.
pub(super) struct Launched {
    pub(super) gateway: RunningGateway,
    pub(super) found: Discovery,
    pub(super) home: TestHome,
}

/// Starts a Gateway in a fresh home for `test` whose profile loads the
/// real model at `context` with 8-bit conversation memory, as the first-run
/// settings give it (PLAN.md, the owner's decision of 2026-11-19), with
/// `extra` added to the settings and `entry` to the model's entry, without
/// waiting for the load; `None` when the suite's variables are not set.
pub(super) fn launch(test: &str, context: u32, extra: &str, entry: &str) -> Option<Launched> {
    let (program, gguf) = program_and_model()?;
    let home = TestHome::new(test).unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"real-test-key\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n\n{extra}\n\n\
             [[local_model]]\nname = \"{NAME}\"\nsource = \"{}\"\ncontext = {context}\n\
             cache_type_k = \"q8_0\"\ncache_type_v = \"q8_0\"\n{entry}\n\n\
             [[profile]]\nname = \"default\"\nmodels = [\"{NAME}\"]\n",
            toml_path(&gguf)
        ),
    )
    .unwrap();
    gateway_conformance::select_profile(&settings, "default").unwrap();
    let command = GatewayCommand::new(&home).env("RUNVIL_LLAMA_SERVER", &program);
    let (gateway, found) = start_live(&home, command).unwrap();
    Some(Launched {
        gateway,
        found,
        home,
    })
}

/// Starts a Gateway in a fresh home for `test` whose profile loads the
/// real model at `context`, with `extra` added to the settings, and waits
/// until `/v1/models` lists it; `None` when the suite's variables are not
/// set.
pub(super) fn start(test: &str, context: u32, extra: &str) -> Option<RealModel> {
    start_with(test, context, extra, "")
}

/// As [`start`], with `entry` added to the model's entry.
pub(super) fn start_with(test: &str, context: u32, extra: &str, entry: &str) -> Option<RealModel> {
    let Launched {
        gateway,
        found,
        home,
    } = launch(test, context, extra, entry)?;
    let started = Instant::now();
    let entry = loop {
        let list: Value = request(found.port, "GET", "/v1/models", &[&found.bearer()])
            .unwrap()
            .json()
            .unwrap();
        if let Some(entry) = list["data"].as_array().and_then(|data| data.first()) {
            break entry.clone();
        }
        let log = fs::read_to_string(log_path(&home)).unwrap_or_default();
        assert!(
            !log.lines().any(|line| line.contains(" ERROR ")),
            "the load failed:\n{log}\n{}",
            server_logs(&home)
        );
        assert!(
            started.elapsed() < LOAD_LIMIT,
            "not listed after {LOAD_LIMIT:?}:\n{log}\n{}",
            server_logs(&home)
        );
        std::thread::sleep(Duration::from_millis(500));
    };
    eprintln!("{NAME} listed after {:?}", started.elapsed());
    Some(RealModel {
        gateway,
        found,
        entry,
        home,
    })
}

/// The model server's log files in `home` (`logs/llama-*.log`),
/// with their names.
pub(super) fn server_log_files(home: &TestHome) -> Vec<(String, String)> {
    let folder = home.home().join(".runvil").join("logs");
    let mut files = Vec::new();
    for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_log = std::path::Path::new(&name)
            .extension()
            .is_some_and(|extension| extension == "log");
        if name.starts_with("llama-") && is_log {
            let text = fs::read_to_string(entry.path()).unwrap_or_default();
            files.push((name, text));
        }
    }
    files.sort();
    files
}

/// The model server's log files, each with its name, for a failure's
/// message.
pub(super) fn server_logs(home: &TestHome) -> String {
    let mut text = String::new();
    for (name, log) in server_log_files(home) {
        text.push_str("--- ");
        text.push_str(&name);
        text.push('\n');
        text.push_str(&log);
    }
    text
}

/// The model server's port, from its log file's name
/// (`llama-<name>-<port>.log`).
fn server_port(home: &TestHome) -> u16 {
    let files = server_log_files(home);
    assert_eq!(files.len(), 1, "{files:?}");
    let name = &files[0].0;
    let port = name
        .strip_suffix(".log")
        .and_then(|stem| stem.rsplit('-').next())
        .and_then(|port| port.parse().ok());
    port.unwrap_or_else(|| panic!("no port in {name}"))
}

/// Prints the model server log's lines on its memory, devices and speeds
/// (seen with `--no-capture`), stops the Gateway, checks its model server
/// went with it, and removes the home.
pub(super) fn finish(model: RealModel) {
    for (name, log) in server_log_files(&model.home) {
        let marks = ["KV", "offload", "eval time", "flash_attn", "Vulkan0"];
        for line in log
            .lines()
            .filter(|line| marks.iter().any(|mark| line.contains(mark)))
        {
            eprintln!("{name}: {line}");
        }
    }
    let port = server_port(&model.home);
    model.gateway.kill().unwrap();
    wait_until_closed(port, Duration::from_secs(30));
    model.home.remove().unwrap();
}

#[test]
fn s1_7_s1_10_s6_21_s11_8_s11_11_s11_13_c5_1_a_real_model_starts_with_its_builds_options_and_is_listed()
 {
    let Some(model) = start("real_model_is_listed", CONTEXT, "") else {
        return;
    };
    let entry = &model.entry;
    assert_eq!(entry["id"], NAME, "{entry}");
    assert_eq!(entry["kind"], "chat", "{entry}");
    assert_eq!(entry["context"], CONTEXT, "{entry}");
    assert_eq!(entry["thinking"], "switchable", "{entry}");
    // The real build's help lists every option S-11.8 and S-11.11 name,
    // so its command line (the first line of its log) has them all, and
    // the model server started with them.
    let files = server_log_files(&model.home);
    let first = files[0].1.lines().next().unwrap_or_default().to_owned();
    let slots = toml_path(&slots_dir(&model.home));
    let command = first.replace('\\', "/");
    for option in [
        " -c 8192 ",
        " --fit on ",
        " --flash-attn on ",
        " --cache-type-k q8_0 ",
        " --cache-type-v q8_0 ",
        " --metrics ",
        " --no-context-shift ",
        &format!(" --slot-save-path {slots}"),
    ] {
        assert!(command.contains(option), "{option:?} missing: {first}");
    }
    assert!(slots_dir(&model.home).is_dir());
    finish(model);
}
