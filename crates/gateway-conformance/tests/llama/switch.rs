//! Switching llama.cpp builds while the Gateway runs (S-13.4, S-13.10,
//! S-13.19, S-13.20, S-13.27, S-13.32, S-13.33), checked from outside.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, start_live};
use gateway_conformance::http::{RawResponse, post};
use gateway_conformance::{GatewayCommand, TestHome};
use gateway_fakes::github::GithubConfig;
use gateway_fakes::llama;
use gateway_fakes::rule::Rule;
use serde_json::{Value, json};

use super::job::settings_with_a_model;
use super::tests::{
    BACKGROUND, TAG, asset_name, configure, downloads, finish, installed_in, launch, own,
    requests_for, wait_for_log, with_github,
};
use super::update::{ended, job, load, phase, record};

/// `POST /admin/llama/backend` with `body`.
fn switch_raw(found: &Discovery, body: &str) -> RawResponse {
    post(found.port, "/admin/llama/backend", &[&found.bearer()], body).unwrap()
}

/// `POST /admin/llama/backend` with `body`: always 200; the answer.
fn switch(found: &Discovery, body: &str) -> Value {
    let answer = switch_raw(found, body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()
}

/// Checks `answer` says not started, with `reason` and `message`.
fn not_started(answer: &Value, reason: &str, message: &str) {
    assert_eq!(answer["started"], false, "{answer}");
    assert_eq!(answer["reason"], reason, "{answer}");
    assert_eq!(answer["message"], message, "{answer}");
}

/// Writes an install record of the Vulkan build without a remembered
/// choice (S-13.20) in the Gateway's own llama.cpp folder.
fn old_vulkan_record(home: &TestHome) {
    let old = json!({
        "tag": TAG, "backend": "vulkan", "asset": asset_name("vulkan"),
        "sha256": "0".repeat(64), "size_bytes": 1, "binary": llama::program_name(),
        "installed_at": "2026-11-18T08:28:45Z",
    });
    let path = own(home).join("llama.cpp").join("runvil-llama.json");
    fs::write(path, old.to_string()).unwrap();
}

#[test]
fn s13_32_s13_33_s13_4_s13_20_switch_installs_another_build_and_remembers_it() {
    let (home, server, _) = with_github("s13_32_switch_installs_another_build", |_, _| {});
    installed_in(&home, &own(&home).join("llama.cpp"));
    old_vulkan_record(&home);
    let (gateway, found) = launch(&home, &server);
    wait_for_log(&home, "using llama-server at");
    // An old record counts as a choice of its build (S-13.20): already set.
    let answer = switch(&found, r#"{"backend": "vulkan"}"#);
    not_started(
        &answer,
        "llama_backend_selected",
        "llama.cpp is already set to vulkan.",
    );
    assert_eq!(answer["job"]["state"], "success", "{answer}");
    assert_eq!(answer["job"]["progress"], 1.0);
    assert_eq!(answer["job"]["operation"], "switch");
    // S-13.32: `message` and `error` both hold the refusal's message.
    assert_eq!(
        answer["job"]["message"],
        "llama.cpp is already set to vulkan."
    );
    assert_eq!(
        answer["job"]["error"],
        "llama.cpp is already set to vulkan."
    );
    // No such build for this computer (no NVIDIA or AMD tool runs in the
    // tests).
    for backend in ["cuda", "rocm"] {
        let answer = switch(&found, &json!({"backend": backend}).to_string());
        not_started(
            &answer,
            "llama_backend_unavailable",
            &format!("No {backend} llama.cpp build is available for this machine."),
        );
        assert_eq!(answer["job"]["state"], "error", "{answer}");
        assert_eq!(answer["job"]["error"], answer["message"]);
    }
    let answer = switch(&found, r#"{"backend": "cpu", "ignored": 1}"#);
    assert_eq!(answer["started"], true, "{answer}");
    assert_eq!(answer["reason"], Value::Null);
    assert_eq!(answer["message"], Value::Null);
    assert_eq!(answer["job"]["state"], "running");
    assert_eq!(answer["job"]["requested_backend"], "cpu");
    assert_eq!(answer["job"]["from_tag"], TAG);
    let job = ended(&found);
    assert_eq!(job["state"], "success", "{job}");
    assert_eq!(job["phase"], "done");
    assert_eq!(job["progress"], 1.0);
    assert_eq!(job["to_tag"], TAG);
    assert_eq!(job["reload_required"], false);
    assert_eq!(job["message"], "llama.cpp is now running on cpu.");
    let installed = record(&home);
    assert_eq!(installed["backend"], "cpu", "{installed}");
    assert_eq!(installed["backend_choice"], "cpu");
    assert_eq!(installed["asset"], asset_name("cpu"));
    assert_eq!(downloads(&home).len(), 1);
    // The installed release was read by its tag (S-13.4).
    let by_tag = format!("/repos/ggml-org/llama.cpp/releases/tags/{TAG}");
    assert!(!requests_for(&home, &by_tag).is_empty());
    // Remembered: asking again changes nothing.
    let answer = switch(&found, r#"{"backend": "cpu"}"#);
    not_started(
        &answer,
        "llama_backend_selected",
        "llama.cpp is already set to cpu.",
    );
    finish(home, server, gateway);
}

#[test]
fn s13_33_s13_10_same_build_rewrites_record_only() {
    // Listed over 1 GB: a switch to the build already installed is not
    // checked (S-13.10) and downloads nothing.
    let (home, server, _) = with_github("s13_33_same_build_rewrites_record_only", |asset, _| {
        asset.size = Some(2_000_000_000);
    });
    settings_with_a_model(&home, "");
    installed_in(&home, &own(&home).join("llama.cpp"));
    let before = record(&home);
    assert_eq!(before["backend_choice"], "auto");
    let (gateway, found) = launch(&home, &server);
    wait_for_log(&home, "using llama-server at");
    let loaded = load(&found);
    assert_eq!(loaded.status, 200, "{}", loaded.text());
    let answer = switch(&found, r#"{"backend": "vulkan"}"#);
    assert_eq!(answer["started"], true, "{answer}");
    let job = ended(&found);
    assert_eq!(job["state"], "success", "{job}");
    assert_eq!(job["reload_required"], true);
    assert_eq!(job["error"], Value::Null);
    assert_eq!(
        job["message"],
        "llama.cpp is now running on vulkan. Reload your model to use it."
    );
    let mut expected = before.clone();
    expected["backend_choice"] = json!("vulkan");
    assert_eq!(record(&home), expected);
    assert!(downloads(&home).is_empty());
    // Every local model was unloaded; loads work again.
    assert_eq!(phase(&found), "unloaded");
    let again = load(&found);
    assert_eq!(again.status, 200, "{}", again.text());
    finish(home, server, gateway);
}

#[test]
fn s13_33_s13_10_failure_before_stopping_models_says_no_model_stopped() {
    let (home, server, _) = with_github("s13_33_failure_before_stopping", |asset, _| {
        asset.size = Some(2_000_000_000);
    });
    settings_with_a_model(&home, "");
    installed_in(&home, &own(&home).join("llama.cpp"));
    let before = record(&home);
    let (gateway, found) = launch(&home, &server);
    wait_for_log(&home, "using llama-server at");
    assert_eq!(load(&found).status, 200);
    let answer = switch(&found, r#"{"backend": "cpu"}"#);
    assert_eq!(answer["started"], true, "{answer}");
    let job = ended(&found);
    assert_eq!(job["state"], "error", "{job}");
    assert_eq!(
        job["message"],
        "Could not switch llama.cpp to cpu; no model was stopped."
    );
    assert_eq!(
        job["error"],
        "the cpu build is 2.0 GB, over the 1 GB limit; ask again with confirm_large to download it"
    );
    assert_eq!(job["reload_required"], false);
    // The model still runs, and nothing was downloaded or changed.
    assert_eq!(phase(&found), "ready");
    assert!(downloads(&home).is_empty());
    assert_eq!(record(&home), before);
    // With `confirm_large` it switches.
    let answer = switch(&found, r#"{"backend": "cpu", "confirm_large": true}"#);
    assert_eq!(answer["started"], true, "{answer}");
    let job = ended(&found);
    assert_eq!(job["state"], "success", "{job}");
    assert_eq!(record(&home)["backend"], "cpu");
    finish(home, server, gateway);
}

#[test]
fn s13_32_body_refusals_then_the_source() {
    let (home, server, _) = with_github("s13_32_body_refusals_then_the_source", |_, _| {});
    let folder = home.root().join("bin");
    installed_in(&home, &folder);
    let command = GatewayCommand::new(&home)
        .env("RUNVIL_GITHUB_API_URL", server.url())
        .env("RUNVIL_LLAMA_SERVER", &folder);
    let (gateway, found) = start_live(&home, command).unwrap();
    wait_for_log(&home, "using llama-server at");
    for (body, message, param) in [
        ("[]", "Invalid JSON in request body: ", None),
        ("{", "Invalid JSON in request body: ", None),
        ("{}", "backend: required field is missing", Some("backend")),
        (
            r#"{"backend": "metal"}"#,
            "backend: must be one of auto, cpu, cuda, rocm, vulkan",
            Some("backend"),
        ),
        (
            r#"{"backend": "cpu", "confirm_large": "yes"}"#,
            "confirm_large: must be true or false",
            Some("confirm_large"),
        ),
    ] {
        let answer = switch_raw(&found, body);
        assert_eq!(answer.status, 400, "{body}: {}", answer.text());
        let error = answer.json().unwrap()["error"].clone();
        assert_eq!(error["code"], "malformed_request", "{error}");
        assert_eq!(error["type"], "invalid_request_error", "{error}");
        assert!(
            error["message"].as_str().unwrap().starts_with(message),
            "{error}"
        );
        assert_eq!(error.get("param").and_then(Value::as_str), param, "{error}");
    }
    // Nothing happened: the job is still idle.
    assert_eq!(job(&found)["state"], "idle");
    let answer = switch(&found, r#"{"backend": "cpu"}"#);
    not_started(
        &answer,
        "llama_path_configured",
        "RUNVIL_LLAMA_SERVER names the llama-server to use; the Gateway won't replace it. Switch that build yourself, or unset it to use the Gateway's own install.",
    );
    assert_eq!(answer["job"]["state"], "error");
    assert!(downloads(&home).is_empty());
    finish(home, server, gateway);
}

#[test]
fn s13_32_the_latest_release_unavailable_ends_the_job() {
    let (home, server, _) = with_github("s13_32_latest_release_unavailable", |_, _| {});
    installed_in(&home, &own(&home).join("llama.cpp"));
    configure(
        &home,
        &GithubConfig {
            rules: vec![Rule::new("/repos/", 500, "down")],
            ..GithubConfig::default()
        },
    );
    let (gateway, found) = launch(&home, &server);
    wait_for_log(&home, "using llama-server at");
    let answer = switch(&found, r#"{"backend": "cpu"}"#);
    not_started(
        &answer,
        "llama_release_unavailable",
        "Could not verify the available llama.cpp backends. Try again online.",
    );
    assert_eq!(answer["job"]["state"], "error", "{answer}");
    assert_eq!(answer["job"]["error"], answer["message"]);
    assert!(answer["job"]["finished_at"].is_string(), "{answer}");
    assert!(downloads(&home).is_empty());
    finish(home, server, gateway);
}

#[test]
fn s13_32_a_llama_server_path_setting_is_not_switched() {
    let (home, server, _) = with_github("s13_32_llama_server_path_setting", |_, _| {});
    let program = installed_in(&home, &home.root().join("bin"));
    let setting = program.display().to_string().replace('\\', "/");
    settings_with_a_model(&home, &format!("llama_server_path = \"{setting}\""));
    let (gateway, found) = launch(&home, &server);
    wait_for_log(&home, "using llama-server at");
    let answer = switch(&found, r#"{"backend": "cpu"}"#);
    not_started(
        &answer,
        "llama_path_configured",
        "llama_server_path in gateway.toml names the llama-server to use; the Gateway won't replace it. Switch that build yourself, or remove the setting to use the Gateway's own install.",
    );
    assert_eq!(answer["job"]["state"], "error", "{answer}");
    assert!(downloads(&home).is_empty());
    finish(home, server, gateway);
}

#[test]
fn s13_32_a_llama_cpp_the_gateway_did_not_install_is_not_managed() {
    let (home, server, _) = with_github("s13_32_not_managed", |_, _| {});
    // Files that are not an install: nothing is installed automatically,
    // and no llama-server is found (source `none`).
    let folder = own(&home).join("llama.cpp");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("other.txt"), b"not ours").unwrap();
    let (gateway, found) = launch(&home, &server);
    wait_for_log(&home, "not installing llama.cpp automatically");
    let answer = switch(&found, r#"{"backend": "cpu"}"#);
    not_started(
        &answer,
        "llama_not_managed",
        "This llama.cpp was not installed by the Gateway, so its backend cannot be switched from here. Install the Gateway's own copy with runvil-gateway --install-llama-cpp.",
    );
    assert_eq!(answer["job"]["state"], "error", "{answer}");
    assert_eq!(fs::read(folder.join("other.txt")).unwrap(), b"not ours");
    finish(home, server, gateway);
}

#[test]
fn s13_27_loads_refused_503_during_a_switch() {
    // About three seconds of download, to catch the switch installing.
    let (home, server, _) = with_github("s13_27_loads_refused_during_a_switch", |asset, size| {
        asset.bytes_per_second = Some((size / 3).max(1));
    });
    settings_with_a_model(&home, "");
    installed_in(&home, &own(&home).join("llama.cpp"));
    let (gateway, found) = launch(&home, &server);
    wait_for_log(&home, "using llama-server at");
    assert_eq!(load(&found).status, 200);
    let answer = switch(&found, r#"{"backend": "cpu"}"#);
    assert_eq!(answer["started"], true, "{answer}");
    // Once it downloads, the checks have passed and models are stopped.
    let started = Instant::now();
    while job(&found)["phase"] != "downloading" {
        assert!(started.elapsed() < BACKGROUND, "{}", job(&found));
        thread::sleep(Duration::from_millis(50));
    }
    let refusal = load(&found);
    assert_eq!(refusal.status, 503, "{}", refusal.text());
    assert_eq!(refusal.header("retry-after"), Some("5"));
    assert_eq!(
        refusal.json().unwrap()["error"],
        json!({"message": "llama.cpp is being updated; try again shortly", "type": "server_error", "code": "model_busy"})
    );
    let job = ended(&found);
    assert_eq!(job["state"], "success", "{job}");
    assert_eq!(job["reload_required"], true);
    // Allowed again once it ended.
    let again = load(&found);
    assert_eq!(again.status, 200, "{}", again.text());
    finish(home, server, gateway);
}
