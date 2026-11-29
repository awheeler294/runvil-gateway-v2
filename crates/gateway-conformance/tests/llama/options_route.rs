//! `GET /admin/llama/options` (S-11.14), checked from outside: the
//! options the fake llama-server's help lists, read once per program file
//! (S-11.13), and the answer when the help cannot be read.

use std::fs;
use std::path::PathBuf;

use gateway_conformance::discovery::{Discovery, start_live};
use gateway_conformance::http::{RawResponse, request};
use gateway_conformance::{GatewayCommand, RunningGateway, TestHome, fake_exe};
use gateway_fakes::llama::{self, Control, Mode};
use serde_json::{Value, json};

use super::tests::{state, wait_for_log};

/// `GET /admin/llama/options<query>` with the key.
fn options(found: &Discovery, query: &str) -> RawResponse {
    let path = format!("/admin/llama/options{query}");
    request(found.port, "GET", &path, &[&found.bearer()]).unwrap()
}

/// The 200 answer to `GET /admin/llama/options<query>`.
fn answered(found: &Discovery, query: &str) -> Value {
    let answer = options(found, query);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()
}

/// A test home with the fake llama-server told `control`; its program.
fn with_program(test: &str, control: &Control) -> (TestHome, PathBuf) {
    let home = TestHome::new(test).unwrap();
    let bin = home.root().join("llama-bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(state(&home)).unwrap();
    let program =
        llama::install(&fake_exe("fake-llama-server").unwrap(), &bin, &state(&home)).unwrap();
    llama::write_control(&state(&home), control).unwrap();
    (home, program)
}

/// Starts a Gateway using `program`, and waits until start-up has looked
/// for it (the log then says `found`).
fn launch(home: &TestHome, program: &PathBuf, found: &str) -> (RunningGateway, Discovery) {
    let command = GatewayCommand::new(home).env("RUNVIL_LLAMA_SERVER", program);
    let started = start_live(home, command).unwrap();
    wait_for_log(home, found);
    started
}

/// How many times the fake was run with `--help`.
fn help_runs(home: &TestHome) -> usize {
    llama::runs(&state(home))
        .unwrap()
        .iter()
        .filter(|run| run.args.mode == Mode::Help)
        .count()
}

/// Checks the fields that never depend on the help.
fn check_limits(answer: &Value) {
    let (max_bytes, budget) = if cfg!(windows) {
        (24_576, 24_575)
    } else {
        (32_768, 0)
    };
    assert_eq!(answer["max_bytes"], max_bytes, "{answer}");
    assert_eq!(answer["windows_command_budget"], budget, "{answer}");
    let managed: Vec<&str> = answer["managed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    let mut sorted = managed.clone();
    sorted.sort_unstable();
    assert_eq!(managed, sorted);
    for name in [
        "-np",
        "--parallel",
        "--port",
        "--api-key",
        "--slot-save-path",
        "-h",
    ] {
        assert!(managed.contains(&name), "{name} in {managed:?}");
    }
    assert!(!managed.contains(&"-c"), "{managed:?}");
}

/// Checks the answer of a help that was not read.
fn check_unverified(answer: &Value) {
    assert_eq!(answer["probe_ok"], false, "{answer}");
    assert_eq!(answer["flags"], json!({}), "{answer}");
    assert_eq!(answer["switch_flags"], json!([]), "{answer}");
    assert_eq!(answer["default_parallel_slots"], 4, "{answer}");
    assert_eq!(answer["parallel_slots_clamped"], false, "{answer}");
    check_limits(answer);
}

#[test]
fn s11_14_s11_13_lists_the_options_the_model_server_help_gives() {
    let (home, program) = with_program("s11_14_lists_the_options", &Control::default());
    let (gateway, found) = launch(&home, &program, "using llama-server at");
    let answer = answered(&found, "");
    assert_eq!(answer["probe_ok"], true, "{answer}");
    let flags = &answer["flags"];
    for name in ["-c", "--ctx-size"] {
        assert_eq!(
            flags[name], "size of the prompt context (default: 0, 0 = loaded from model)",
            "{answer}"
        );
    }
    assert_eq!(
        flags["--chat-template-file"],
        "set custom jinja chat template file"
    );
    assert_eq!(
        flags["--device"],
        "comma-separated list of devices to use for offloading (none = don't offload)"
    );
    assert_eq!(flags["-h"], "print usage and exit");
    assert_eq!(flags.get("-----"), None);
    assert_eq!(
        answer["switch_flags"],
        json!([
            "--context-shift",
            "--help",
            "--jinja",
            "--metrics",
            "--mlock",
            "--no-context-shift",
            "--no-metrics",
            "--no-mmap",
            "--no-webui",
            "--usage",
            "--version",
            "-h",
        ])
    );
    // The fake's help does not list `--kv-unified`.
    assert_eq!(answer["default_parallel_slots"], 1, "{answer}");
    assert_eq!(answer["parallel_slots_clamped"], true, "{answer}");
    check_limits(&answer);

    // Read once per program file; `managed_only` does not ask at all.
    assert_eq!(help_runs(&home), 1);
    assert_eq!(answered(&found, "?managed_only=false"), answer);
    check_unverified(&answered(&found, "?managed_only=true"));
    check_unverified(&answered(&found, "?managed_only=on"));
    assert_eq!(help_runs(&home), 1);

    // A word that is not one of its values, and no key.
    let refused = options(&found, "?managed_only=maybe");
    assert_eq!(refused.status, 400, "{}", refused.text());
    let body = refused.json().unwrap();
    assert_eq!(body["error"]["code"], "malformed_request", "{body}");
    assert_eq!(body["error"]["param"], "managed_only", "{body}");
    let keyless = request(found.port, "GET", "/admin/llama/options", &[]).unwrap();
    assert_eq!(keyless.status, 401, "{}", keyless.text());
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s11_14_s11_13_a_help_that_prints_nothing_is_unverified() {
    let control = Control {
        help: Some(String::new()),
        ..Control::default()
    };
    let (home, program) = with_program("s11_14_a_help_that_prints_nothing", &control);
    let (gateway, found) = launch(&home, &program, "using llama-server at");
    check_unverified(&answered(&found, ""));
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s11_14_no_model_server_never_fails_the_route() {
    let home = TestHome::new("s11_14_no_model_server").unwrap();
    let missing = home.root().join("missing");
    let (gateway, found) = launch(&home, &missing, "no llama-server found (");
    check_unverified(&answered(&found, ""));
    gateway.kill().unwrap();
    home.remove().unwrap();
}
