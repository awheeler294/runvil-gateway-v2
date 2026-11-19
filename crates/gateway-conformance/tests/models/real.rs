//! The real-model test of milestone 2.3 (PLAN.md, the real-model suite):
//! the built Gateway starts a real llama-server for a real GGUF file and
//! lists it in `GET /v1/models` with its context and thinking.
//!
//! It runs only in the real suite (`cargo nextest run --profile real`), and
//! passes quietly unless both variables are set on the test runner:
//! `RUNVIL_GATEWAY_TEST_LLAMA_SERVER`, the llama-server program to use, and
//! `RUNVIL_GATEWAY_TEST_GGUF`, a Qwen3 GGUF file (PLAN.md: the automated
//! tests use `Qwen3-1.7B-Q4_K_M.gguf`). Nothing is downloaded; the Gateway's
//! own folders are in the test folder, which is removed afterwards.

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{log_path, settings_path, start_live};
use gateway_conformance::http::request;
use gateway_conformance::{GatewayCommand, NO_HF, TestHome};
use serde_json::Value;

use super::tests::toml_path;

/// How long a real model may take to load.
const LOAD_LIMIT: Duration = Duration::from_secs(600);

/// The model's name in the test's settings.
const NAME: &str = "qwen3-real";

#[test]
fn s1_7_s1_10_s6_21_c5_1_a_real_model_is_listed_with_its_context_and_thinking() {
    let program = std::env::var_os("RUNVIL_GATEWAY_TEST_LLAMA_SERVER");
    let gguf = std::env::var_os("RUNVIL_GATEWAY_TEST_GGUF");
    let (Some(program), Some(gguf)) = (program, gguf) else {
        eprintln!(
            "skipped: set RUNVIL_GATEWAY_TEST_LLAMA_SERVER and RUNVIL_GATEWAY_TEST_GGUF to run it"
        );
        return;
    };
    let gguf = std::path::PathBuf::from(gguf);
    assert!(gguf.is_file(), "no GGUF file at {}", gguf.display());
    let home = TestHome::new("real_model_is_listed").unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"real-test-key\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n\n\
             [[local_model]]\nname = \"{NAME}\"\nsource = \"{}\"\ncontext = 16384\n\n\
             [[profile]]\nname = \"default\"\nmodels = [\"{NAME}\"]\n",
            toml_path(&gguf)
        ),
    )
    .unwrap();
    let command = GatewayCommand::new(&home).env("RUNVIL_LLAMA_SERVER", &program);
    let (gateway, found) = start_live(&home, command).unwrap();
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
            "the load failed:\n{log}"
        );
        assert!(
            started.elapsed() < LOAD_LIMIT,
            "not listed after {LOAD_LIMIT:?}:\n{log}"
        );
        std::thread::sleep(Duration::from_millis(500));
    };
    assert_eq!(entry["id"], NAME, "{entry}");
    assert_eq!(entry["kind"], "chat", "{entry}");
    assert_eq!(entry["context"], 16384, "{entry}");
    assert_eq!(entry["thinking"], "switchable", "{entry}");
    gateway.kill().unwrap();
    home.remove().unwrap();
}
