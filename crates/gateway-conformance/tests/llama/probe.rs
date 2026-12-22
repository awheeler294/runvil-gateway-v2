//! The Vulkan reading through the load route and model report (S-12.5,
//! S-13.36, S-13.37, S-13.39, S-13.40), with the real probe loading fake
//! ggml libraries.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gateway_conformance::discovery::{Discovery, start_live};
use gateway_conformance::http::{BODY_LIMIT, RawResponse, request, send_post};
use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};
use gateway_fakes::ggml::{self, Control as ProbeControl, Device as ProbeDevice};
use gateway_fakes::llama::{Control as LlamaControl, RunRecord, STATE_DIR_VARIABLE, Start};
use serde_json::Value;

use super::job::settings_with_a_model;
use super::tests::{installed_in, own, state, wait_for_log};

/// S-13.37's warning.
const WARNING: &str = "The auto-selected Vulkan build hard-crashed (stopped making progress) during startup; retrying once with llama.cpp devices disabled";

fn libraries() -> [&'static str; 3] {
    if cfg!(windows) {
        ["ggml-base.dll", "ggml-vulkan.dll", "ggml-cpu.dll"]
    } else if cfg!(target_os = "macos") {
        [
            "libggml-base.dylib",
            "libggml-vulkan.dylib",
            "libggml-cpu.dylib",
        ]
    } else {
        ["libggml-base.so", "libggml-vulkan.so", "libggml-cpu.so"]
    }
}

/// A model server whose first start never becomes ready and keeps printing
/// start-up lines, and whose later starts succeed.
fn stalled_then_ready() -> LlamaControl {
    LlamaControl {
        starts: vec![
            Start {
                never_ready: true,
                quiet_load: false,
                ..Start::default()
            },
            Start::default(),
        ],
        ..LlamaControl::default()
    }
}

/// A home whose own Vulkan llama.cpp install holds the fake ggml libraries
/// told `probe` and the fake llama-server `llama_control`; its ggml control
/// file.
fn home_with(
    test: &str,
    probe: &ProbeControl,
    llama_control: &LlamaControl,
    timeouts: &str,
) -> (TestHome, PathBuf) {
    let home = TestHome::new(test).unwrap();
    let folder = own(&home).join("llama.cpp");
    installed_in(&home, &folder);
    for library in libraries() {
        fs::write(folder.join(library), b"").unwrap();
    }
    settings_with_a_model(&home, timeouts);
    gateway_fakes::llama::write_control(&state(&home), llama_control).unwrap();
    let control_path = home.root().join("ggml-control.json");
    ggml::install(&folder, &control_path, probe).unwrap();
    (home, control_path)
}

fn launch(home: &TestHome, control_path: &Path) -> (RunningGateway, Discovery) {
    let command = GatewayCommand::new(home)
        .env(ggml::CONTROL_VARIABLE, control_path)
        .env(STATE_DIR_VARIABLE, state(home));
    let started = start_live(home, command).unwrap();
    wait_for_log(home, "using llama-server at");
    started
}

fn load(found: &Discovery, reload: bool) -> RawResponse {
    load_body(
        found,
        &serde_json::json!({"model": "tiny", "reload": reload}),
    )
}

fn load_body(found: &Discovery, body: &Value) -> RawResponse {
    let body = body.to_string();
    let mut connection =
        send_post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    connection
        .set_read_timeout(Duration::from_secs(45))
        .unwrap();
    connection.read_response_within(BODY_LIMIT).unwrap()
}

/// `GET /admin/status`'s entry named `name`.
fn status_row(found: &Discovery, name: &str) -> Value {
    let answer = request(found.port, "GET", "/admin/status", &[&found.bearer()]).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    let status = answer.json().unwrap();
    status["local_models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no status entry for {name}: {status}"))
}

/// `GET /admin/library`'s row named `name`.
fn library_row(found: &Discovery, name: &str) -> Value {
    let answer = request(found.port, "GET", "/admin/library", &[&found.bearer()]).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    let listed = answer.json().unwrap();
    listed["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no library row for {name}: {listed}"))
}

fn loaded(answer: &RawResponse) -> Value {
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()
}

fn starts(home: &TestHome) -> Vec<RunRecord> {
    gateway_fakes::llama::runs(&state(home))
        .unwrap()
        .into_iter()
        .filter(|run| run.start.is_some())
        .collect()
}

fn on_processor(run: &RunRecord) -> bool {
    let wanted = ["--gpu-layers", "0", "--fit", "off", "--device", "none"];
    let argv = &run.args.argv;
    argv.windows(wanted.len()).any(|words| words == wanted)
        && !argv.windows(2).any(|words| words == ["--fit", "on"])
}

fn finish(home: TestHome, gateway: RunningGateway) {
    gateway.kill().unwrap();
    home.remove().unwrap();
}

/// How many `--list-devices` invocations the fake llama-server recorded.
fn device_lists(home: &TestHome) -> usize {
    gateway_fakes::llama::runs(&state(home))
        .unwrap()
        .into_iter()
        .filter(|run| run.args.mode == gateway_fakes::llama::Mode::ListDevices)
        .count()
}

/// A vendor out-of-memory line.
const OOM: &str = "ggml_backend_vulkan_buffer_type_alloc_buffer: vulkan: out of memory";

#[test]
fn s12_9_s13_40_devices_reading_loads_on_the_card_and_is_detected_afresh_each_load() {
    let probe = ProbeControl::devices(&[ProbeDevice {
        index: 0,
        integrated: Some(true),
        free: 1,
        total: 2,
        name: "AMD Radeon 780M".to_owned(),
        description: None,
    }]);
    let (home, control_path) =
        home_with("probe_devices_load", &probe, &LlamaControl::default(), "");
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], Value::Null, "{body}");
    assert_eq!(status_row(&found, "tiny")["cpu_fallback"], Value::Null);
    assert_eq!(library_row(&found, "tiny")["cpu_fallback"], Value::Null);
    assert_eq!(ggml::runs(&control_path).unwrap().len(), 1);
    let runs = starts(&home);
    assert_eq!(runs.len(), 1);
    assert!(!on_processor(&runs[0]));
    // A report inside 5 seconds uses that fresh detection (S-12.9).
    let report = request(found.port, "GET", "/admin/system", &[&found.bearer()]).unwrap();
    assert_eq!(report.status, 200);
    assert_eq!(report.json().unwrap()["gpu_source"], "vulkan-probe");
    assert_eq!(ggml::runs(&control_path).unwrap().len(), 1);
    // A load detects afresh even with that fresh report cache.
    let body = loaded(&load(&found, true));
    assert_eq!(body["cpu_fallback"], Value::Null, "{body}");
    assert_eq!(ggml::runs(&control_path).unwrap().len(), 2);
    finish(home, gateway);
}

#[test]
fn s12_9_oom_retry_steps_reuse_one_reading_and_each_load_probes_afresh() {
    let probe = ProbeControl::devices(&[ProbeDevice {
        index: 0,
        integrated: None,
        free: 1,
        total: 2,
        name: "Some card".to_owned(),
        description: None,
    }]);
    let control = LlamaControl {
        starts: vec![
            Start {
                refuse_at_start: Some(OOM.to_owned()),
                ..Start::default()
            },
            Start::default(),
        ],
        ..LlamaControl::default()
    };
    let (home, control_path) = home_with("probe_oom_retry_reading", &probe, &control, "");
    two_slots(&home);
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], Value::Null, "{body}");
    assert_eq!(
        body["fit_retries"],
        serde_json::json!(["fit_off"]),
        "{body}"
    );
    assert_eq!(starts(&home).len(), 2);
    assert_eq!(
        ggml::runs(&control_path).unwrap().len(),
        1,
        "one reading for the load's retry steps"
    );
    let body = loaded(&load(&found, true));
    assert_eq!(body["cpu_fallback"], Value::Null, "{body}");
    assert_eq!(
        ggml::runs(&control_path).unwrap().len(),
        2,
        "each load probes afresh"
    );
    finish(home, gateway);
}

#[test]
fn s13_35_s12_9_a_gpu_layers_set_load_starts_no_probe_or_device_list() {
    let probe = ProbeControl::devices(&[ProbeDevice {
        index: 0,
        integrated: None,
        free: 1,
        total: 2,
        name: "Some card".to_owned(),
        description: None,
    }]);
    let control = LlamaControl {
        list_devices_delay_ms: 20_000,
        ..LlamaControl::default()
    };
    let (home, control_path) = home_with("probe_gpu_layers_no_probe", &probe, &control, "");
    let (gateway, found) = launch(&home, &control_path);
    let body = serde_json::json!({"model": "tiny", "gpu_layers": 99}).to_string();
    let mut connection =
        send_post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    connection
        .set_read_timeout(Duration::from_secs(45))
        .unwrap();
    let answer = connection.read_response_within(BODY_LIMIT).unwrap();
    let body = loaded(&answer);
    assert_eq!(body["cpu_fallback"], Value::Null, "{body}");
    assert!(ggml::runs(&control_path).unwrap().is_empty());
    assert_eq!(device_lists(&home), 0);
    finish(home, gateway);
}

#[test]
fn s13_35_s12_9_a_cpu_build_load_starts_no_probe_or_device_list() {
    let probe = ProbeControl::devices(&[ProbeDevice {
        index: 0,
        integrated: None,
        free: 1,
        total: 2,
        name: "Some card".to_owned(),
        description: None,
    }]);
    let control = LlamaControl {
        list_devices_delay_ms: 20_000,
        ..LlamaControl::default()
    };
    let (home, control_path) = home_with("probe_cpu_build_no_probe", &probe, &control, "");
    let folder = own(&home).join("llama.cpp");
    for library in libraries() {
        if library.contains("ggml-vulkan") {
            fs::remove_file(folder.join(library)).unwrap();
        }
    }
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], Value::Null, "{body}");
    assert!(ggml::runs(&control_path).unwrap().is_empty());
    assert_eq!(device_lists(&home), 0);
    finish(home, gateway);
}

#[test]
fn s13_37_s13_40_a_none_reading_starts_on_the_processor_at_once() {
    let (home, control_path) = home_with(
        "probe_none_load",
        &ProbeControl::default(),
        &LlamaControl::default(),
        "",
    );
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_no_device", "{body}");
    assert_eq!(
        status_row(&found, "tiny")["cpu_fallback"],
        "vulkan_no_device"
    );
    assert_eq!(
        library_row(&found, "tiny")["cpu_fallback"],
        "vulkan_no_device"
    );
    let runs = starts(&home);
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert!(on_processor(&runs[0]), "{runs:?}");
    assert!(wait_for_log(&home, "vulkan_no_device").contains("WARN"));
    // The other reasons are decided again at each start (S-13.39).
    let devices = ProbeControl::devices(&[ProbeDevice {
        index: 0,
        integrated: None,
        free: 1,
        total: 2,
        name: "Some card".to_owned(),
        description: None,
    }]);
    ggml::write_control(&control_path, &devices).unwrap();
    let body = loaded(&load(&found, true));
    assert_eq!(body["cpu_fallback"], Value::Null, "{body}");
    assert_eq!(status_row(&found, "tiny")["cpu_fallback"], Value::Null);
    assert_eq!(library_row(&found, "tiny")["cpu_fallback"], Value::Null);
    let runs = starts(&home);
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert!(!on_processor(&runs[1]), "{runs:?}");
    finish(home, gateway);
}

#[test]
fn s13_36_s13_40_an_error_reading_loads_normally_on_the_card() {
    let (home, control_path) = home_with(
        "probe_error_load",
        &ProbeControl::failed("no Vulkan library"),
        &LlamaControl::default(),
        "",
    );
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], Value::Null, "{body}");
    let runs = starts(&home);
    assert_eq!(runs.len(), 1);
    assert!(!on_processor(&runs[0]));
    finish(home, gateway);
}

#[test]
fn s13_36_s13_37_s13_40_a_suspect_stalled_start_replays_once_on_the_processor() {
    let probe = ProbeControl {
        crash: true,
        ..ProbeControl::default()
    };
    let (home, control_path) = home_with(
        "probe_crash_stall_replay",
        &probe,
        &stalled_then_ready(),
        "\n[timeouts]\nload_stall_seconds = 2\nload_max_seconds = 10\n",
    );
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_stall", "{body}");
    assert_eq!(
        status_row(&found, "tiny")["cpu_fallback"],
        "vulkan_startup_stall"
    );
    assert_eq!(
        library_row(&found, "tiny")["cpu_fallback"],
        "vulkan_startup_stall"
    );
    let runs = starts(&home);
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert!(!on_processor(&runs[0]), "{runs:?}");
    assert!(on_processor(&runs[1]), "{runs:?}");
    assert!(wait_for_log(&home, WARNING).contains("WARN"));
    finish(home, gateway);
}

#[test]
fn s13_36_s13_37_s13_40_a_timeout_reading_makes_the_start_suspect() {
    let probe = ProbeControl {
        delay_ms: 20_000,
        ..ProbeControl::default()
    };
    let (home, control_path) = home_with(
        "probe_timeout_stall_replay",
        &probe,
        &stalled_then_ready(),
        "\n[timeouts]\nload_stall_seconds = 2\nload_max_seconds = 10\n",
    );
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_stall", "{body}");
    let runs = starts(&home);
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert!(on_processor(&runs[1]), "{runs:?}");
    finish(home, gateway);
}

#[test]
fn s13_37_s13_40_a_hard_crash_on_the_card_replays_on_the_processor() {
    let probe = ProbeControl {
        crash: true,
        ..ProbeControl::default()
    };
    let control = LlamaControl {
        starts: vec![
            Start {
                abort_at_start: Some("fake crash".to_owned()),
                ..Start::default()
            },
            Start::default(),
        ],
        ..LlamaControl::default()
    };
    let (home, control_path) = home_with("probe_hard_crash_replay", &probe, &control, "");
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    assert_eq!(
        status_row(&found, "tiny")["cpu_fallback"],
        "vulkan_startup_crash"
    );
    assert_eq!(
        library_row(&found, "tiny")["cpu_fallback"],
        "vulkan_startup_crash"
    );
    let runs = starts(&home);
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert!(!on_processor(&runs[0]), "{runs:?}");
    assert!(on_processor(&runs[1]), "{runs:?}");
    assert!(wait_for_log(&home, WARNING).contains("WARN"));
    finish(home, gateway);
}

#[test]
fn s13_39_a_kept_crash_reload_with_gpu_layers_zero_starts_on_processor_without_probe() {
    let probe = ProbeControl::devices(&[ProbeDevice {
        index: 0,
        integrated: Some(true),
        free: 1,
        total: 2,
        name: "Some card".to_owned(),
        description: None,
    }]);
    let control = LlamaControl {
        starts: vec![
            Start {
                abort_at_start: Some("fake crash".to_owned()),
                ..Start::default()
            },
            Start::default(),
            Start::default(),
        ],
        ..LlamaControl::default()
    };
    let (home, control_path) = home_with("probe_kept_gpu_layers_zero", &probe, &control, "");
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    assert_eq!(ggml::runs(&control_path).unwrap().len(), 1);
    // Reload with the route's `gpu_layers` 0: still on the processor, with
    // no new probe (S-13.39).
    let body = loaded(&load_body(
        &found,
        &serde_json::json!({"model": "tiny", "reload": true, "gpu_layers": 0}),
    ));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    assert_eq!(
        status_row(&found, "tiny")["cpu_fallback"],
        "vulkan_startup_crash"
    );
    let runs = starts(&home);
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert!(!on_processor(&runs[0]), "{runs:?}");
    assert!(on_processor(&runs[1]), "{runs:?}");
    assert!(on_processor(&runs[2]), "{runs:?}");
    assert_eq!(ggml::runs(&control_path).unwrap().len(), 1, "no new probe");
    finish(home, gateway);
}

#[test]
fn s13_39_a_kept_crash_reload_skips_a_slow_crashing_probe() {
    let probe = ProbeControl::devices(&[ProbeDevice {
        index: 0,
        integrated: None,
        free: 1,
        total: 2,
        name: "Some card".to_owned(),
        description: None,
    }]);
    let control = LlamaControl {
        starts: vec![
            Start {
                abort_at_start: Some("fake crash".to_owned()),
                ..Start::default()
            },
            Start::default(),
            Start::default(),
        ],
        ..LlamaControl::default()
    };
    let (home, control_path) = home_with("probe_kept_crash_skips_probe", &probe, &control, "");
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    assert_eq!(ggml::runs(&control_path).unwrap().len(), 1);
    // A probe run now would wait and then crash for 20 seconds.
    ggml::write_control(
        &control_path,
        &ProbeControl {
            delay_ms: 20_000,
            crash: true,
            ..ProbeControl::default()
        },
    )
    .unwrap();
    let started = std::time::Instant::now();
    let body = loaded(&load(&found, true));
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "reload was slow: {:?}",
        started.elapsed()
    );
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    let runs = starts(&home);
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert!(on_processor(&runs[2]), "{runs:?}");
    assert_eq!(ggml::runs(&control_path).unwrap().len(), 1, "no new probe");
    finish(home, gateway);
}

/// The `tiny` entry with `parallel = 2`, so more retry steps apply.
fn two_slots(home: &TestHome) {
    let settings = gateway_conformance::discovery::settings_path(home);
    let text = fs::read_to_string(&settings).unwrap();
    fs::write(&settings, format!("{text}parallel = 2\n")).unwrap();
}

#[test]
fn s13_37_s13_40_a_failed_suspect_stall_replay_never_starts_a_second_round() {
    let probe = ProbeControl {
        crash: true,
        ..ProbeControl::default()
    };
    let control = LlamaControl {
        starts: vec![
            Start {
                never_ready: true,
                ..Start::default()
            },
            Start {
                refuse_at_start: Some(OOM.to_owned()),
                ..Start::default()
            },
            Start::default(),
        ],
        ..LlamaControl::default()
    };
    let (home, control_path) = home_with(
        "probe_stall_replay_oom",
        &probe,
        &control,
        "\n[timeouts]\nload_stall_seconds = 2\nload_max_seconds = 10\n",
    );
    two_slots(&home);
    let (gateway, found) = launch(&home, &control_path);
    let answer = load(&found, false);
    assert_eq!(answer.status, 502, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["error"]["code"], "model_load_failed");
    let runs = starts(&home);
    assert_eq!(runs.len(), 2, "never a second round: {runs:?}");
    assert!(!on_processor(&runs[0]), "{runs:?}");
    assert!(on_processor(&runs[1]), "{runs:?}");
    finish(home, gateway);
}

#[test]
fn s13_37_s13_40_a_failed_no_device_replay_never_starts_a_second_round() {
    let control = LlamaControl {
        starts: vec![
            Start {
                refuse_at_start: Some(OOM.to_owned()),
                ..Start::default()
            },
            Start::default(),
        ],
        ..LlamaControl::default()
    };
    let (home, control_path) = home_with(
        "probe_no_device_replay_oom",
        &ProbeControl::default(),
        &control,
        "",
    );
    two_slots(&home);
    let (gateway, found) = launch(&home, &control_path);
    let answer = load(&found, false);
    assert_eq!(answer.status, 502, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["error"]["code"], "model_load_failed");
    let runs = starts(&home);
    assert_eq!(runs.len(), 1, "never a second round: {runs:?}");
    assert!(on_processor(&runs[0]), "{runs:?}");
    finish(home, gateway);
}

#[test]
fn s13_37_s13_38_a_no_device_copy_failure_fails_without_starting_a_card() {
    let (home, control_path) = home_with(
        "probe_no_device_no_cpu",
        &ProbeControl::default(),
        &LlamaControl::default(),
        "",
    );
    let folder = own(&home).join("llama.cpp");
    for library in libraries() {
        if library.contains("ggml-cpu") {
            fs::remove_file(folder.join(library)).unwrap();
        }
    }
    let (gateway, found) = launch(&home, &control_path);
    let answer = load(&found, false);
    assert_eq!(answer.status, 502, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["error"]["code"], "model_load_failed", "{body}");
    let message = body["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("no processor library"), "{message}");
    let runs = starts(&home);
    assert!(runs.is_empty(), "no card start: {runs:?}");
    assert!(wait_for_log(&home, "no processor library").contains("WARN"));
    finish(home, gateway);
}

#[test]
fn s13_36_s13_37_a_suspect_reading_ended_by_the_total_limit_is_not_replayed() {
    let probe = ProbeControl {
        crash: true,
        ..ProbeControl::default()
    };
    let control = LlamaControl {
        starts: vec![Start {
            never_ready: true,
            quiet_load: true,
            ..Start::default()
        }],
        ..LlamaControl::default()
    };
    // The suspect start's window is 10 s, but the total limit is 2 s.
    let (home, control_path) = home_with(
        "probe_suspect_total_limit",
        &probe,
        &control,
        "\n[timeouts]\nload_stall_seconds = 10\nload_max_seconds = 2\n",
    );
    let (gateway, found) = launch(&home, &control_path);
    let answer = load(&found, false);
    assert_eq!(answer.status, 502, "{}", answer.text());
    let body = answer.json().unwrap();
    let message = body["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("startup time limit reached"), "{message}");
    let runs = starts(&home);
    assert_eq!(runs.len(), 1, "no replay after the total limit: {runs:?}");
    assert!(!on_processor(&runs[0]), "{runs:?}");
    let log = wait_for_log(&home, "startup time limit reached");
    assert!(!log.contains(WARNING), "{log}");
    finish(home, gateway);
}

#[test]
fn s12_17_s13_39_a_change_of_cards_forgets_a_kept_processor_fallback() {
    let probe = ProbeControl::devices(&[ProbeDevice {
        index: 0,
        integrated: None,
        free: 1,
        total: 2,
        name: "Some card".to_owned(),
        description: None,
    }]);
    let control = LlamaControl {
        starts: vec![
            Start {
                abort_at_start: Some("fake crash".to_owned()),
                ..Start::default()
            },
            Start::default(),
            Start::default(),
        ],
        ..LlamaControl::default()
    };
    let (home, control_path) = home_with("probe_cards_forget_fallback", &probe, &control, "");
    let (gateway, found) = launch(&home, &control_path);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    assert_eq!(starts(&home).len(), 2);
    // Naming a card changes the choice from none to one card: the kept
    // processor fallback is forgotten and the next start tries the card.
    let body = loaded(&load_body(
        &found,
        &serde_json::json!({"model": "tiny", "gpus": [0]}),
    ));
    assert_eq!(body["cpu_fallback"], Value::Null, "{body}");
    let runs = starts(&home);
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert!(!on_processor(&runs[2]), "{runs:?}");
    assert!(
        runs[2]
            .args
            .argv
            .windows(2)
            .any(|words| words == ["--device", "Vulkan0"]),
        "{:?}",
        runs[2].args.argv
    );
    finish(home, gateway);
}
