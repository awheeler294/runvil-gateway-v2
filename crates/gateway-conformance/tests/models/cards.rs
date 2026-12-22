//! Choosing graphics cards on the load and validate routes, from outside
//! (S-12.11 to S-12.17, S-9.17, S-10.5 to S-10.7, S-10.28, S-13.39): the
//! command line and environment the fake model server records for cuda,
//! rocm, vulkan and cpu builds, one and two cards from the fake device
//! list, the 400 `invalid_gpus` refusals, a card removed since chosen, and
//! `reload_required`.

use std::fmt::Write as _;
use std::fs;
use std::thread;
use std::time::Duration;

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::{GatewayCommand, RunningGateway};
use gateway_fakes::llama::{self, Control, RunRecord};
use serde_json::{Value, json};

use super::applied::{config, stage_and_apply};
use super::loads::call;
use super::tests::{
    Setup, finish, get, launch, model_file, runs, setup, toml_path, wait_for_list, wait_for_runs,
};

/// The model the profile does not load.
const OTHER: &str = "other";

/// A `--list-devices` answer with cards named `<prefix>0`, `<prefix>1`, ...
fn devices(prefix: &str, names: &[&str]) -> String {
    let mut text = String::from("Available devices:\n");
    for (index, name) in names.iter().enumerate() {
        let _ = writeln!(text, "  {prefix}{index}: {name} (8192 MiB, 7168 MiB free)");
    }
    text
}

/// A control that records the card environment and prints `devices`.
fn control(devices: &str) -> Control {
    Control {
        devices: Some(devices.to_owned()),
        record_env: vec![
            "HIP_VISIBLE_DEVICES".to_owned(),
            "CUDA_DEVICE_ORDER".to_owned(),
        ],
        ..Control::default()
    }
}

/// The setup of `models`, with `libraries` beside the fake model server.
fn card_setup(
    test: &str,
    libraries: &[&str],
    devices: &str,
    models: &[(&str, &str)],
    extra: &str,
) -> Setup {
    let setup = setup(test, &control(devices), models, extra);
    let bin = setup.program.parent().unwrap();
    for library in libraries {
        fs::write(bin.join(library), b"").unwrap();
    }
    setup
}

/// Starts the Gateway with `vars` added to its own environment.
fn launch_with(setup: &Setup, vars: &[(&str, &str)]) -> (RunningGateway, Discovery) {
    let mut command = GatewayCommand::new(&setup.home).env("RUNVIL_LLAMA_SERVER", &setup.program);
    for (name, value) in vars {
        command = command.env(name, value);
    }
    start_live(&setup.home, command).unwrap()
}

/// A minimal valid GGUF header so the validate route reads the file.
fn gguf_header() -> Vec<u8> {
    let mut out = b"GGUF".to_vec();
    out.extend(3u32.to_le_bytes());
    out.extend(0u64.to_le_bytes());
    out.extend(0u64.to_le_bytes());
    out
}

/// Writes a valid GGUF header at `name`'s model file.
fn write_gguf(setup: &Setup, name: &str) {
    fs::write(model_file(&setup.home, name), gguf_header()).unwrap();
}

/// The load route's answer to `body`.
fn load(found: &Discovery, body: &Value) -> (u16, Value) {
    call(found, "/admin/load-model", body)
}

/// The validate route's answer to `body`.
fn validate(found: &Discovery, body: &Value) -> (u16, Value) {
    call(found, "/admin/validate-model", body)
}

/// The value after the `nth` (from 0) occurrence of `option` in `args`.
fn nth_value(args: &[String], option: &str, nth: usize) -> Option<String> {
    args.iter()
        .enumerate()
        .filter(|(_, arg)| *arg == option)
        .nth(nth)
        .and_then(|(index, _)| args.get(index + 1).cloned())
}

/// The position of `word` in `args`.
fn position(args: &[String], word: &str) -> usize {
    args.iter()
        .position(|arg| arg == word)
        .unwrap_or_else(|| panic!("no {word:?} in {args:?}"))
}

/// `name`'s `reload_required` in `GET /admin/library`.
fn reload_required(found: &Discovery, name: &str) -> Value {
    get(found, "/admin/library")["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == name)
        .unwrap()["reload_required"]
        .clone()
}

/// `name`'s `load_settings` in `GET /admin/model-info`.
fn load_settings(found: &Discovery, name: &str) -> Value {
    get(found, &format!("/admin/model-info?model={name}"))["load_settings"].clone()
}

/// The model's phase and error in `GET /admin/load-progress?model=name`.
fn progress(found: &Discovery, name: &str) -> Value {
    get(found, &format!("/admin/load-progress?model={name}"))
}

/// `answer` is a 400 `invalid_gpus` with `message`.
fn assert_invalid_gpus(answer: (u16, Value), message: &str) {
    let (status, body) = answer;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"]["type"], "invalid_request_error", "{body}");
    assert_eq!(body["error"]["code"], "invalid_gpus", "{body}");
    assert_eq!(body["error"]["message"], message, "{body}");
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one run per build in order, one card then two cards, all checked together"
)]
fn s12_14_s12_15_s12_16_s12_17_each_build_runs_on_one_then_two_cards() {
    // (build, libraries, device prefix, device names)
    let builds: [(&str, &[&str], &str, &[&str]); 4] = [
        (
            "vulkan",
            &["ggml-base.dll", "ggml-vulkan.dll"],
            "Vulkan",
            &["Fake Vulkan GPU", "Fake Vulkan GPU Two"],
        ),
        (
            "cuda",
            &["ggml-base.dll", "ggml-cuda.dll"],
            "CUDA",
            &["Fake NVIDIA GPU", "Fake NVIDIA GPU Two"],
        ),
        (
            "rocm",
            &["ggml-base.dll", "ggml-hip.dll"],
            "ROCm",
            &["Fake AMD GPU", "Fake AMD GPU Two"],
        ),
        (
            "cpu",
            &["ggml-base.dll", "ggml-cpu.dll"],
            "CPU",
            &["Fake CPU", "Fake CPU Two"],
        ),
    ];
    for (backend, libraries, prefix, names) in builds {
        let test = format!("cards_builds_{backend}");
        let setup = card_setup(
            &test,
            libraries,
            &devices(prefix, names),
            &[("m", "gpus = [0]\n")],
            "",
        );
        let (gateway, found) = launch(&setup);
        wait_for_list(&found, &["m"]);
        let run0 = runs(&setup).remove(0);
        let args = &run0.args.argv;
        assert_eq!(load_settings(&found, "m")["gpus"], json!([0]), "{backend}");
        assert_eq!(
            load_settings(&found, "m")["tensor_split"],
            Value::Null,
            "{backend}"
        );
        match backend {
            "vulkan" => {
                assert_eq!(
                    nth_value(args, "--device", 0).as_deref(),
                    Some("Vulkan0"),
                    "{backend}: {args:?}"
                );
                assert_eq!(nth_value(args, "--split-mode", 0), None, "{backend}");
                assert_eq!(nth_value(args, "--tensor-split", 0), None, "{backend}");
                assert_eq!(run0.env.get("CUDA_VISIBLE_DEVICES"), None, "{backend}");
                assert_eq!(run0.env.get("HIP_VISIBLE_DEVICES"), None, "{backend}");
                assert_eq!(run0.env.get("CUDA_DEVICE_ORDER"), None, "{backend}");
            }
            "cuda" => {
                assert_eq!(nth_value(args, "--device", 0), None, "{backend}");
                assert_eq!(nth_value(args, "--split-mode", 0), None, "{backend}");
                assert_eq!(run0.cuda_visible_devices.as_deref(), Some("0"), "{backend}");
                assert_eq!(run0.env.get("HIP_VISIBLE_DEVICES"), None, "{backend}");
                assert_eq!(run0.env.get("CUDA_DEVICE_ORDER"), None, "{backend}");
            }
            "rocm" => {
                assert_eq!(nth_value(args, "--device", 0), None, "{backend}");
                assert_eq!(nth_value(args, "--split-mode", 0), None, "{backend}");
                assert_eq!(run0.cuda_visible_devices.as_deref(), Some("0"), "{backend}");
                assert_eq!(
                    run0.env.get("HIP_VISIBLE_DEVICES").map(String::as_str),
                    Some("0"),
                    "{backend}"
                );
                assert_eq!(run0.env.get("CUDA_DEVICE_ORDER"), None, "{backend}");
            }
            _ => {
                assert_eq!(
                    nth_value(args, "--device", 0).as_deref(),
                    Some("CPU0"),
                    "{backend}: {args:?}"
                );
                assert_eq!(nth_value(args, "--split-mode", 0), None, "{backend}");
                assert_eq!(nth_value(args, "--tensor-split", 0), None, "{backend}");
                assert_eq!(run0.env.get("CUDA_VISIBLE_DEVICES"), None, "{backend}");
                assert_eq!(run0.env.get("HIP_VISIBLE_DEVICES"), None, "{backend}");
                assert_eq!(run0.env.get("CUDA_DEVICE_ORDER"), None, "{backend}");
            }
        }
        assert_eq!(reload_required(&found, "m"), false, "{backend}");

        // Two cards and a tensor split, by the load route (S-12.17):
        // started again on them.
        let (status, body) = load(
            &found,
            &json!({"model": "m", "gpus": [1, 0], "tensor_split": [3, 1.5]}),
        );
        assert_eq!(status, 200, "{backend}: {body}");
        let started = wait_for_runs(&setup, 2);
        assert_eq!(started.len(), 2, "{backend}");
        let run1 = &started[1];
        let args = &run1.args.argv;
        assert_eq!(
            load_settings(&found, "m")["gpus"],
            json!([1, 0]),
            "{backend}"
        );
        assert_eq!(
            load_settings(&found, "m")["tensor_split"],
            json!([3.0, 1.5]),
            "{backend}"
        );
        match backend {
            "vulkan" => {
                assert_eq!(
                    nth_value(args, "--device", 0).as_deref(),
                    Some("Vulkan1,Vulkan0"),
                    "{backend}: {args:?}"
                );
                assert_eq!(
                    nth_value(args, "--split-mode", 0).as_deref(),
                    Some("layer"),
                    "{backend}"
                );
                assert_eq!(
                    nth_value(args, "--tensor-split", 0).as_deref(),
                    Some("3,1.5"),
                    "{backend}"
                );
                assert_eq!(run1.env.get("CUDA_DEVICE_ORDER"), None, "{backend}");
            }
            "cuda" => {
                assert_eq!(nth_value(args, "--device", 0), None, "{backend}");
                assert_eq!(
                    nth_value(args, "--split-mode", 0).as_deref(),
                    Some("layer"),
                    "{backend}"
                );
                assert_eq!(
                    nth_value(args, "--tensor-split", 0).as_deref(),
                    Some("3,1.5"),
                    "{backend}"
                );
                assert_eq!(
                    run1.cuda_visible_devices.as_deref(),
                    Some("1,0"),
                    "{backend}"
                );
                assert_eq!(
                    run1.env.get("CUDA_DEVICE_ORDER").map(String::as_str),
                    Some("PCI_BUS_ID"),
                    "{backend}"
                );
                assert_eq!(run1.env.get("HIP_VISIBLE_DEVICES"), None, "{backend}");
            }
            "rocm" => {
                assert_eq!(nth_value(args, "--device", 0), None, "{backend}");
                assert_eq!(
                    nth_value(args, "--split-mode", 0).as_deref(),
                    Some("layer"),
                    "{backend}"
                );
                assert_eq!(
                    nth_value(args, "--tensor-split", 0).as_deref(),
                    Some("3,1.5"),
                    "{backend}"
                );
                assert_eq!(
                    run1.cuda_visible_devices.as_deref(),
                    Some("1,0"),
                    "{backend}"
                );
                assert_eq!(
                    run1.env.get("HIP_VISIBLE_DEVICES").map(String::as_str),
                    Some("1,0"),
                    "{backend}"
                );
                assert_eq!(run1.env.get("CUDA_DEVICE_ORDER"), None, "{backend}");
            }
            _ => {
                assert_eq!(
                    nth_value(args, "--device", 0).as_deref(),
                    Some("CPU1,CPU0"),
                    "{backend}: {args:?}"
                );
                assert_eq!(
                    nth_value(args, "--split-mode", 0).as_deref(),
                    Some("layer"),
                    "{backend}"
                );
                assert_eq!(
                    nth_value(args, "--tensor-split", 0).as_deref(),
                    Some("3,1.5"),
                    "{backend}"
                );
                assert_eq!(run1.env.get("CUDA_DEVICE_ORDER"), None, "{backend}");
            }
        }
        assert_eq!(reload_required(&found, "m"), false, "{backend}");
        // The same cards again: answered and nothing started again (S-12.17).
        let (status, body) = load(
            &found,
            &json!({"model": "m", "gpus": [1, 0], "tensor_split": [3, 1.5]}),
        );
        assert_eq!(status, 200, "{backend}: {body}");
        assert_eq!(runs(&setup).len(), 2, "{backend}");
        finish(setup, gateway);
    }
}

#[test]
fn s12_14_extra_args_come_after_the_card_options_and_win() {
    let setup = card_setup(
        "cards_extra_args_win",
        &["ggml-base.dll", "ggml-vulkan.dll"],
        &devices("Vulkan", &["Fake Vulkan GPU", "Fake Vulkan GPU Two"]),
        &[(
            "m",
            "gpus = [1, 0]\ntensor_split = [3, 1.5]\n\
             extra_args = [\"--device\", \"Vulkan9\", \"--split-mode\", \"row\", \"--tensor-split\", \"1,1\"]\n",
        )],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let run = runs(&setup).remove(0);
    let args = &run.args.argv;
    assert_eq!(
        nth_value(args, "--device", 0).as_deref(),
        Some("Vulkan1,Vulkan0"),
        "{args:?}"
    );
    assert_eq!(
        nth_value(args, "--device", 1).as_deref(),
        Some("Vulkan9"),
        "{args:?}"
    );
    assert_eq!(
        nth_value(args, "--split-mode", 0).as_deref(),
        Some("layer"),
        "{args:?}"
    );
    assert_eq!(
        nth_value(args, "--split-mode", 1).as_deref(),
        Some("row"),
        "{args:?}"
    );
    assert_eq!(
        nth_value(args, "--tensor-split", 0).as_deref(),
        Some("3,1.5"),
        "{args:?}"
    );
    assert_eq!(
        nth_value(args, "--tensor-split", 1).as_deref(),
        Some("1,1"),
        "{args:?}"
    );
    assert!(position(args, "Vulkan9") > position(args, "Vulkan1,Vulkan0"));
    finish(setup, gateway);
}

#[test]
fn s12_15_s11_23_the_models_env_still_replaces_the_card_environment() {
    let setup = card_setup(
        "cards_model_env_wins",
        &["ggml-base.dll", "ggml-cuda.dll"],
        &devices("CUDA", &["Fake NVIDIA GPU", "Fake NVIDIA GPU Two"]),
        &[(
            "m",
            "gpus = [1, 0]\ntensor_split = [3, 1.5]\n\
             env = { CUDA_VISIBLE_DEVICES = \"7\", CUDA_DEVICE_ORDER = \"FASTEST_FIRST\" }\n",
        )],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let run: RunRecord = runs(&setup).remove(0);
    assert_eq!(run.cuda_visible_devices.as_deref(), Some("7"));
    assert_eq!(
        run.env.get("CUDA_DEVICE_ORDER").map(String::as_str),
        Some("FASTEST_FIRST")
    );
    finish(setup, gateway);
}

#[test]
fn s12_12_the_load_and_validate_routes_refuse_bad_cards_with_400_invalid_gpus() {
    for route in ["load", "validate"] {
        let setup = setup(
            &format!("cards_invalid_gpus_{route}"),
            &Control::default(),
            &[("m", "")],
            "",
        );
        write_gguf(&setup, "m");
        let (gateway, found) = launch(&setup);
        wait_for_list(&found, &["m"]);
        let before = runs(&setup).len();
        for (body, want) in [
            (
                json!({"model": "m", "gpus": "0"}),
                "`gpus` must be a list of whole numbers",
            ),
            (
                json!({"model": "m", "gpus": [0.5]}),
                "`gpus` must be a list of whole numbers",
            ),
            (
                json!({"model": "m", "tensor_split": "3"}),
                "`tensor_split` must be a list of numbers",
            ),
            (
                json!({"model": "m", "tensor_split": [3, "1"]}),
                "`tensor_split` must be a list of numbers",
            ),
            (
                json!({"model": "m", "gpus": [0, 0]}),
                "Invalid gpus [0, 0]: duplicate GPU IDs are not allowed. Parent-visible GPUs: [0]",
            ),
            (
                json!({"model": "m", "gpus": [-1]}),
                "Invalid gpus [-1]: GPU IDs must be non-negative. Rejected IDs: [-1]. Parent-visible GPUs: [0]",
            ),
            (
                json!({"model": "m", "tensor_split": [-1]}),
                "tensor_split entries must be finite and non-negative",
            ),
            (
                json!({"model": "m", "tensor_split": [0, 0]}),
                "tensor_split must have a positive total",
            ),
            (
                json!({"model": "m", "gpus": [0, 1], "tensor_split": [3]}),
                "tensor_split must have one entry per GPU in gpus (2)",
            ),
        ] {
            let mut body = body;
            if route == "load" {
                body["reload"] = json!(true);
            }
            let answer = if route == "load" {
                load(&found, &body)
            } else {
                validate(&found, &body)
            };
            assert_invalid_gpus(answer, want);
        }
        // The running model is still ready and nothing was started.
        wait_for_list(&found, &["m"]);
        assert_eq!(runs(&setup).len(), before);
        assert_eq!(reload_required(&found, "m"), false);
        assert_eq!(load_settings(&found, "m")["gpus"], Value::Null);
        assert_eq!(load_settings(&found, "m")["tensor_split"], Value::Null);
        finish(setup, gateway);
    }
}

#[test]
fn s12_13_cards_outside_the_detected_list_are_refused_on_cuda() {
    let setup = card_setup(
        "cards_outside_cuda",
        &["ggml-base.dll", "ggml-cuda.dll"],
        &devices("CUDA", &["Fake NVIDIA GPU", "Fake NVIDIA GPU Two"]),
        &[("m", "")],
        "",
    );
    write_gguf(&setup, "m");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let before = runs(&setup).len();
    let message = "Invalid gpus [5]: requested GPUs [5] are outside the parent-visible set [0, 1]";
    // Validate and load, naming a card that is not detected.
    assert_invalid_gpus(
        validate(&found, &json!({"model": "m", "gpus": [5]})),
        message,
    );
    assert_invalid_gpus(
        load(&found, &json!({"model": "m", "gpus": [5], "reload": true})),
        message,
    );
    // State unchanged.
    wait_for_list(&found, &["m"]);
    assert_eq!(runs(&setup).len(), before);
    finish(setup, gateway);
}

#[test]
fn s12_13_duplicate_and_negative_gpus_report_parent_visible_gpus_on_both_routes() {
    let setup = card_setup(
        "cards_duplicate_negative_suffix",
        &["ggml-base.dll", "ggml-cuda.dll"],
        &devices("CUDA", &["Fake NVIDIA GPU", "Fake NVIDIA GPU Two"]),
        &[("m", "")],
        "",
    );
    write_gguf(&setup, "m");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let before = runs(&setup).len();
    for (gpus, message) in [
        (
            json!([0, 0]),
            "Invalid gpus [0, 0]: duplicate GPU IDs are not allowed. Parent-visible GPUs: [0, 1]",
        ),
        (
            json!([-1, 0]),
            "Invalid gpus [-1, 0]: GPU IDs must be non-negative. Rejected IDs: [-1]. Parent-visible GPUs: [0, 1]",
        ),
    ] {
        assert_invalid_gpus(
            validate(&found, &json!({"model": "m", "gpus": gpus.clone()})),
            message,
        );
        assert_invalid_gpus(
            load(&found, &json!({"model": "m", "gpus": gpus, "reload": true})),
            message,
        );
    }
    // State unchanged.
    wait_for_list(&found, &["m"]);
    assert_eq!(runs(&setup).len(), before);
    finish(setup, gateway);
}

#[test]
fn s12_13_a_non_numeric_cuda_visible_devices_refuses_explicit_gpus() {
    let setup = card_setup(
        "cards_cuda_visible_rule1",
        &["ggml-base.dll", "ggml-cuda.dll"],
        &devices("CUDA", &["Fake NVIDIA GPU", "Fake NVIDIA GPU Two"]),
        &[("m", "")],
        "",
    );
    write_gguf(&setup, "m");
    let (gateway, found) = launch_with(&setup, &[("CUDA_VISIBLE_DEVICES", "0,GPU-uuid")]);
    wait_for_list(&found, &["m"]);
    // Rule 1 comes before duplicate and negative checks.
    for (gpus, list) in [
        (json!([0]), "[0]"),
        (json!([0, 0]), "[0, 0]"),
        (json!([-1]), "[-1]"),
    ] {
        let message = format!(
            "Invalid gpus {list}: explicit physical GPU IDs are unsupported when CUDA_VISIBLE_DEVICES uses non-numeric or subdevice entries (\"0,GPU-uuid\"). Omit gpus to use the parent-visible devices."
        );
        assert_invalid_gpus(
            validate(&found, &json!({"model": "m", "gpus": gpus.clone()})),
            &message,
        );
        assert_invalid_gpus(
            load(&found, &json!({"model": "m", "gpus": gpus, "reload": true})),
            &message,
        );
    }
    wait_for_list(&found, &["m"]);
    finish(setup, gateway);
}

#[test]
fn s12_13_on_vulkan_only_the_checks_without_the_cards_apply() {
    let setup = card_setup(
        "cards_vulkan_skips_outside",
        &["ggml-base.dll", "ggml-vulkan.dll"],
        &devices("Vulkan", &["Fake Vulkan GPU"]),
        &[("m", "gpus = [5]\n")],
        "",
    );
    write_gguf(&setup, "m");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let run = runs(&setup).remove(0);
    assert_eq!(
        nth_value(&run.args.argv, "--device", 0).as_deref(),
        Some("Vulkan5"),
        "{:?}",
        run.args.argv
    );
    // Validate takes the fields for its answer and skips the outside check.
    let (status, body) = validate(&found, &json!({"model": "m", "gpus": [5]}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["valid"], true);
    // Duplicate and negative numbers keep S-12.12's plain messages.
    let before = runs(&setup).len();
    for (gpus, message) in [
        (
            json!([0, 0]),
            "Invalid gpus [0, 0]: duplicate GPU IDs are not allowed.",
        ),
        (
            json!([-1]),
            "Invalid gpus [-1]: GPU IDs must be non-negative. Rejected IDs: [-1].",
        ),
    ] {
        assert_invalid_gpus(
            validate(&found, &json!({"model": "m", "gpus": gpus.clone()})),
            message,
        );
        assert_invalid_gpus(
            load(&found, &json!({"model": "m", "gpus": gpus, "reload": true})),
            message,
        );
    }
    wait_for_list(&found, &["m"]);
    assert_eq!(runs(&setup).len(), before);
    finish(setup, gateway);
}

#[test]
fn s12_13_a_card_removed_since_chosen_fails_the_route_and_keeps_the_model() {
    let setup = card_setup(
        "cards_removed_route",
        &["ggml-base.dll", "ggml-cuda.dll"],
        &devices("CUDA", &["Fake NVIDIA GPU", "Fake NVIDIA GPU Two"]),
        &[("m", "gpus = [1]\n")],
        "",
    );
    write_gguf(&setup, "m");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let before = runs(&setup).len();
    // The second card is gone now; detection at the load route is fresh.
    llama::write_control(
        &setup.state,
        &control(&devices("CUDA", &["Fake NVIDIA GPU"])),
    )
    .unwrap();
    let message = "Invalid gpus [1]: requested GPUs [1] are outside the parent-visible set [0]";
    assert_invalid_gpus(
        load(&found, &json!({"model": "m", "reload": true})),
        message,
    );
    assert_invalid_gpus(validate(&found, &json!({"model": "m"})), message);
    // Nothing changed: still ready, no start, no failure.
    wait_for_list(&found, &["m"]);
    assert_eq!(runs(&setup).len(), before);
    assert_eq!(reload_required(&found, "m"), false);
    finish(setup, gateway);
}

#[test]
fn s12_13_a_card_removed_since_chosen_fails_start_up_and_a_request_with_state_failed() {
    let message = "Invalid gpus [1]: requested GPUs [1] are outside the parent-visible set [0]";
    // Start-up profile: failed, and the load route answers 400 invalid_gpus.
    let setup = card_setup(
        "cards_removed_start_up",
        &["ggml-base.dll", "ggml-cuda.dll"],
        &devices("CUDA", &["Fake NVIDIA GPU"]),
        &[("m", "gpus = [1]\n")],
        "",
    );
    let (gateway, found) = launch(&setup);
    let failed = super::tests::wait_until("the model failed at start-up", || {
        let state = progress(&found, "m");
        (state["phase"] == json!("failed")).then_some(state)
    });
    assert_eq!(failed["error"], json!(message));
    assert!(runs(&setup).is_empty());
    assert_invalid_gpus(load(&found, &json!({"model": "m"})), message);
    let state = progress(&found, "m");
    assert_eq!(state["phase"], json!("failed"));
    assert_eq!(state["error"], json!(message));
    finish(setup, gateway);

    // A request on a model outside the profile (`load_on_request`).
    let setup = card_setup(
        "cards_removed_request",
        &["ggml-base.dll", "ggml-cuda.dll"],
        &devices("CUDA", &["Fake NVIDIA GPU"]),
        &[("m", "")],
        "[local]\nload_on_request = true\n",
    );
    let other = model_file(&setup.home, OTHER);
    fs::write(&other, b"GGUF for the fake").unwrap();
    let settings = settings_path(&setup.home);
    let mut text = fs::read_to_string(&settings).unwrap();
    let _ = write!(
        text,
        "\n[[local_model]]\nname = \"{OTHER}\"\nsource = \"{}\"\ngpus = [1]\n",
        toml_path(&other)
    );
    fs::write(&settings, text).unwrap();
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let (status, body) = call(
        &found,
        "/v1/chat/completions",
        &json!({"model": OTHER, "messages": [{"role": "user", "content": "hi"}]}),
    );
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"]["code"], "invalid_gpus", "{body}");
    assert_eq!(body["error"]["message"], message, "{body}");
    let failed = progress(&found, OTHER);
    assert_eq!(failed["phase"], json!("failed"), "{failed}");
    assert_eq!(failed["error"], json!(message));
    assert_eq!(runs(&setup).len(), 1, "only the profile's model started");
    finish(setup, gateway);
}

#[test]
fn s12_13_a_waiting_load_rechecks_a_changed_card_choice_with_fresh_detection() {
    let two = devices("CUDA", &["Fake NVIDIA GPU", "Fake NVIDIA GPU Two"]);
    let mut fakes = control(&two);
    fakes.starts = vec![
        llama::Start {
            load_until_released: true,
            ..llama::Start::default()
        },
        llama::Start::default(),
    ];
    let setup = setup(
        "cards_waiting_invalid_choice",
        &fakes,
        &[("m", "gpus = [0]\n")],
        "",
    );
    let bin = setup.program.parent().unwrap();
    for library in ["ggml-base.dll", "ggml-cuda.dll"] {
        fs::write(bin.join(library), b"").unwrap();
    }
    let (gateway, found) = launch(&setup);
    wait_for_runs(&setup, 1);
    let caller = found.clone();
    let waiting = thread::spawn(move || {
        load(
            &caller,
            &json!({"model": "m", "reload": true, "tensor_split": [3]}),
        )
    });
    // Let the call pass its first checks and wait behind the start-up
    // load, which is still loading.
    thread::sleep(Duration::from_millis(500));
    // The card list shrinks and an apply chooses the card that is gone.
    llama::write_control(
        &setup.state,
        &control(&devices("CUDA", &["Fake NVIDIA GPU"])),
    )
    .unwrap();
    let mut edited = config(&found);
    edited["local_model"][0]["gpus"] = json!([1]);
    stage_and_apply(&found, &edited);
    llama::release_load(&setup.state).unwrap();
    let answer = waiting.join().unwrap();
    assert_invalid_gpus(
        answer,
        "Invalid gpus [1]: requested GPUs [1] are outside the parent-visible set [0]",
    );
    assert_eq!(
        runs(&setup).len(),
        1,
        "no model server starts with the invalid choice"
    );
    wait_for_list(&found, &["m"]);
    assert_eq!(progress(&found, "m")["phase"], json!("ready"));
    assert_eq!(load_settings(&found, "m")["tensor_split"], Value::Null);
    finish(setup, gateway);
}

#[test]
fn s12_17_a_waiting_load_restarts_on_changed_cards() {
    let two = devices("CUDA", &["Fake NVIDIA GPU", "Fake NVIDIA GPU Two"]);
    let mut fakes = control(&two);
    fakes.starts = vec![
        llama::Start {
            load_until_released: true,
            ..llama::Start::default()
        },
        llama::Start::default(),
    ];
    let setup = setup(
        "cards_waiting_changed_choice",
        &fakes,
        &[("m", "gpus = [0]\n")],
        "",
    );
    let bin = setup.program.parent().unwrap();
    for library in ["ggml-base.dll", "ggml-cuda.dll"] {
        fs::write(bin.join(library), b"").unwrap();
    }
    let (gateway, found) = launch(&setup);
    wait_for_runs(&setup, 1);
    let caller = found.clone();
    let waiting = thread::spawn(move || load(&caller, &json!({"model": "m"})));
    // Let the call pass its first checks and wait behind the start-up
    // load, which is still loading.
    thread::sleep(Duration::from_millis(500));
    let mut edited = config(&found);
    edited["local_model"][0]["gpus"] = json!([1]);
    stage_and_apply(&found, &edited);
    llama::release_load(&setup.state).unwrap();
    let answer = waiting.join().unwrap();
    assert_eq!(answer.0, 200, "{}", answer.1);
    let started = runs(&setup);
    assert_eq!(
        started.len(),
        2,
        "the ready model restarts on the cards now in effect"
    );
    assert_eq!(started[1].cuda_visible_devices.as_deref(), Some("1"));
    wait_for_list(&found, &["m"]);
    assert_eq!(reload_required(&found, "m"), false);
    finish(setup, gateway);
}

#[test]
fn s12_17_s10_7_an_applied_card_change_shows_reload_required_and_reloads_on_them() {
    let setup = card_setup(
        "cards_reload_required",
        &["ggml-base.dll", "ggml-cuda.dll"],
        &devices("CUDA", &["Fake NVIDIA GPU", "Fake NVIDIA GPU Two"]),
        &[("m", "gpus = [0]\n")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    assert_eq!(reload_required(&found, "m"), false);
    // Another card in the entry, without changing the running model.
    let mut edited = config(&found);
    edited["local_model"][0]["gpus"] = json!([1]);
    stage_and_apply(&found, &edited);
    assert_eq!(reload_required(&found, "m"), true);
    let count = runs(&setup).len();
    // A load route call naming the same new cards starts it on them.
    let (status, body) = load(&found, &json!({"model": "m"}));
    assert_eq!(status, 200, "{body}");
    let started = wait_for_runs(&setup, count + 1);
    let run = started.last().unwrap();
    assert_eq!(run.cuda_visible_devices.as_deref(), Some("1"));
    assert_eq!(reload_required(&found, "m"), false);
    finish(setup, gateway);
}
