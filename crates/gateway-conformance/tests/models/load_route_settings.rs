//! Milestone 19.7 (feature 12): load settings given on the load route, from
//! outside. `POST /admin/load-model` takes S-11.1's keys marked "yes" that
//! section 11 covers; every call decides the GPU layers, read loosely
//! (S-11.7, S-10.29); what a call gives is kept for the model's later loads
//! until a call gives others, and put back when a call fails (S-10.6);
//! refused settings, a template that cannot be used among them, answer 400
//! `invalid_load_settings` with every problem and stop, load and keep
//! nothing (S-11.2, S-11.21, S-10.28); an apply removing the entry forgets
//! them (S-10.27); and the Settings page's plain body, which Workshop
//! forwards as it is (C-8.4, C-8.5), still loads.

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{RawResponse, post};
use gateway_fakes::llama::{Control, Start};
use serde_json::{Value, json};

use super::applied::{config, stage_and_apply};
use super::tests::{Setup, finish, launch, runs, setup, wait_for_list, wait_until};

/// The entry of `m`: 5 layers chosen by hand and a batch of 64.
const ENTRY: &str = "gpu_layers = 5\nn_batch = 64\n";

/// The load route's answer to `body`.
fn load(found: &Discovery, body: &Value) -> RawResponse {
    post(
        found.port,
        "/admin/load-model",
        &[&found.bearer()],
        &body.to_string(),
    )
    .unwrap()
}

/// Loads with `body`, which must succeed.
fn loaded(found: &Discovery, body: &Value) {
    let answer = load(found, body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["status"], "loaded");
}

/// Unloads `m`.
fn unload(found: &Discovery) {
    let body = json!({ "model": "m" }).to_string();
    let answer = post(found.port, "/admin/unload-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
}

/// The arguments of the model server's last start.
fn last_args(setup: &Setup) -> Vec<String> {
    runs(setup).last().unwrap().args.argv.clone()
}

/// The value given with `option` in `args`.
fn given(args: &[String], option: &str) -> Option<String> {
    let at = args.iter().position(|arg| arg == option)?;
    args.get(at + 1).cloned()
}

#[test]
fn s11_1_s10_6_s11_7_s10_29_a_call_s_settings_reach_the_model_server_and_are_kept() {
    let setup = setup(
        "load_route_settings_kept",
        &Control::default(),
        &[("m", ENTRY)],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let args = last_args(&setup);
    assert_eq!(
        given(&args, "--n-gpu-layers").as_deref(),
        Some("5"),
        "{args:?}"
    );
    unload(&found);
    // The call's settings win; `gpu_layers` read loosely (S-11.7).
    loaded(
        &found,
        &json!({
            "model": "m", "gpu_layers": " 7 ", "n_batch": 256, "n_ubatch": 32,
            "cache_type_k": "Q8_0", "flash_attention": false, "context": "ignored",
        }),
    );
    let args = last_args(&setup);
    assert_eq!(
        given(&args, "--n-gpu-layers").as_deref(),
        Some("7"),
        "{args:?}"
    );
    assert_eq!(
        given(&args, "--batch-size").as_deref(),
        Some("256"),
        "{args:?}"
    );
    assert_eq!(
        given(&args, "--ubatch-size").as_deref(),
        Some("32"),
        "{args:?}"
    );
    assert_eq!(
        given(&args, "--cache-type-k").as_deref(),
        Some("q8_0"),
        "{args:?}"
    );
    // `flash_attention` is not a load route setting: not turned off.
    assert_ne!(
        given(&args, "--flash-attn").as_deref(),
        Some("off"),
        "{args:?}"
    );
    // A call giving no setting decides the layers (fitting, whatever the
    // entry says) and keeps the other remembered settings.
    loaded(&found, &json!({ "model": "m", "reload": true }));
    let args = last_args(&setup);
    assert_eq!(given(&args, "--n-gpu-layers"), None, "{args:?}");
    assert_eq!(given(&args, "--fit").as_deref(), Some("on"), "{args:?}");
    assert_eq!(
        given(&args, "--batch-size").as_deref(),
        Some("256"),
        "{args:?}"
    );
    assert_eq!(
        given(&args, "--ubatch-size").as_deref(),
        Some("32"),
        "{args:?}"
    );
    // A call giving any setting replaces all of the last call's; -1
    // leaves the layers to llama.cpp (S-10.29).
    loaded(
        &found,
        &json!({ "model": "m", "reload": true, "n_ubatch": 16, "gpu_layers": -1 }),
    );
    let args = last_args(&setup);
    assert_eq!(
        given(&args, "--batch-size").as_deref(),
        Some("64"),
        "{args:?}"
    );
    assert_eq!(
        given(&args, "--ubatch-size").as_deref(),
        Some("16"),
        "{args:?}"
    );
    assert_eq!(given(&args, "--cache-type-k"), None, "{args:?}");
    assert_eq!(given(&args, "--n-gpu-layers"), None, "{args:?}");
    assert_eq!(given(&args, "--fit").as_deref(), Some("on"), "{args:?}");
    assert_eq!(runs(&setup).len(), 4);
    finish(setup, gateway);
}

#[test]
fn s11_2_s11_21_s10_28_refused_settings_stop_load_and_keep_nothing() {
    let setup = setup(
        "load_route_settings_refused",
        &Control::default(),
        &[("m", ENTRY)],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let answer = load(
        &found,
        &json!({
            "model": "m", "reload": true, "n_batch": 0, "gpu_layers": true,
            "memory_mapping": "swap",
            "chat_template": "{% with x = 1 %}{{ x }}{% endwith %}",
        }),
    );
    assert_eq!(answer.status, 400, "{}", answer.text());
    let error = answer.json().unwrap()["error"].clone();
    assert_eq!(error["type"], "invalid_request_error");
    assert_eq!(error["code"], "invalid_load_settings");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.starts_with(
            "`gpu_layers`: Expected a number, got a boolean.; \
             `n_batch` must be a whole number from 1 to 65536; \
             `memory_mapping` must be one of auto, none, mmap, mlock, mmap-mlock, direct-io; \
             Chat template can't be used: Line 1: 'with' can't be used"
        ),
        "{message}"
    );
    // Nothing stopped or started: the model still runs, never `failed`.
    assert_eq!(runs(&setup).len(), 1);
    wait_for_list(&found, &["m"]);
    // The model is found first (S-10.5).
    let answer = load(&found, &json!({ "model": "nope", "n_batch": 0 }));
    assert_eq!(answer.status, 404, "{}", answer.text());
    // Nothing kept: the entry's settings.
    loaded(
        &found,
        &json!({ "model": "m", "reload": true, "gpu_layers": 5 }),
    );
    let args = last_args(&setup);
    assert_eq!(
        given(&args, "--batch-size").as_deref(),
        Some("64"),
        "{args:?}"
    );
    assert_eq!(
        given(&args, "--n-gpu-layers").as_deref(),
        Some("5"),
        "{args:?}"
    );
    finish(setup, gateway);
}

#[test]
fn s10_6_a_failed_call_puts_the_earlier_settings_back() {
    let control = Control {
        starts: vec![
            Start::default(),
            Start::default(),
            Start {
                crash_at_start: Some(1),
                ..Start::default()
            },
            Start::default(),
        ],
        ..Control::default()
    };
    let setup = setup(
        "load_route_settings_put_back",
        &control,
        &[("m", ENTRY)],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    loaded(
        &found,
        &json!({ "model": "m", "reload": true, "n_batch": 128 }),
    );
    let answer = load(
        &found,
        &json!({ "model": "m", "reload": true, "n_batch": 512 }),
    );
    assert_eq!(answer.status, 502, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["error"]["code"], "model_load_failed");
    // Stopped to start it again, it stays stopped.
    wait_for_list(&found, &[]);
    loaded(&found, &json!({ "model": "m" }));
    let all = runs(&setup);
    assert_eq!(all.len(), 4);
    let args = &all[3].args.argv;
    assert_eq!(
        given(args, "--batch-size").as_deref(),
        Some("128"),
        "{args:?}"
    );
    finish(setup, gateway);
}

#[test]
fn s10_27_an_apply_removing_the_entry_forgets_what_calls_left_behind() {
    let setup = setup(
        "load_route_settings_forgotten",
        &Control::default(),
        &[("m", ENTRY)],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let original = config(&found);
    loaded(
        &found,
        &json!({ "model": "m", "reload": true, "n_batch": 256 }),
    );
    let mut edited = original.clone();
    edited["local_model"] = json!([]);
    edited["profile"][0]["models"] = json!([]);
    stage_and_apply(&found, &edited);
    wait_for_list(&found, &[]);
    wait_until("the removed model refused", || {
        (load(&found, &json!({ "model": "m" })).status == 404).then_some(())
    });
    stage_and_apply(&found, &original);
    loaded(&found, &json!({ "model": "m" }));
    let args = last_args(&setup);
    assert_eq!(
        given(&args, "--batch-size").as_deref(),
        Some("64"),
        "{args:?}"
    );
    finish(setup, gateway);
}

#[test]
fn c8_5_s11_7_the_settings_page_s_plain_body_still_loads_with_the_entry_s_settings() {
    let setup = setup(
        "load_route_plain_body",
        &Control::default(),
        &[("m", ENTRY)],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    unload(&found);
    // The body Workshop forwards byte for byte from the Settings page.
    let answer = load(&found, &json!({ "model": "m" }));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["status"], "loaded");
    assert_eq!(body["model"], "m");
    let args = last_args(&setup);
    assert_eq!(
        given(&args, "--batch-size").as_deref(),
        Some("64"),
        "{args:?}"
    );
    // Every call decides the layers: left out is fitting (S-11.7).
    assert_eq!(given(&args, "--n-gpu-layers"), None, "{args:?}");
    finish(setup, gateway);
}
