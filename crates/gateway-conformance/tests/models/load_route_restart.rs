//! Milestone 19.8 (feature 12): starting a running model again, and its
//! details, from outside. Two loads are the same when they would start the
//! model server with the same command line and environment (S-11.3), so a
//! load route call starts a ready model again only when its start would
//! differ, or with `reload: true` (S-10.7, S-11.7); a model answering is
//! never stopped this way, and the call keeps nothing (S-10.6); a start
//! that fails leaves it stopped, to start next with the earlier settings
//! (S-10.6). `GET /admin/model-info` shows the settings it would load with
//! now, never its environment (S-9.17).

use std::thread;

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{RawResponse, post};
use gateway_fakes::llama::{self, Control, Hold, Reply, Start};
use serde_json::{Value, json};

use super::applied::{config, stage_and_apply};
use super::tests::{Setup, finish, get, launch, log, runs, setup, wait_for_list, wait_until};

/// A template S-11.20 accepts, and another with the same file.
const TEMPLATE: &str = "{% for message in messages %}{{ message.content }}{% endfor %}";
const OTHER_TEMPLATE: &str = "{% for message in messages %}{{ message.role }}{% endfor %}";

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

/// Loads with `body`, which must succeed; then the model server's starts.
fn loaded(setup: &Setup, found: &Discovery, body: &Value) -> usize {
    let answer = load(found, body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["status"], "loaded");
    runs(setup).len()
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

/// `m`'s `reload_required` in `GET /admin/library`.
fn reload_required(found: &Discovery) -> Value {
    get(found, "/admin/library")["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == "m")
        .unwrap()["reload_required"]
        .clone()
}

#[test]
fn s10_7_s11_7_s11_3_a_call_starts_a_running_model_again_only_when_its_start_differs() {
    let setup = setup(
        "load_route_restart_differs",
        &Control::default(),
        &[("m", "gpu_layers = 5\n")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    assert_eq!(runs(&setup).len(), 1);
    // A plain call decides fitting, unlike the entry's 5 layers: started
    // again (S-11.7).
    assert_eq!(loaded(&setup, &found, &json!({ "model": "m" })), 2);
    let args = last_args(&setup);
    assert_eq!(given(&args, "--n-gpu-layers"), None, "{args:?}");
    assert_eq!(given(&args, "--fit").as_deref(), Some("on"), "{args:?}");
    // The same again: answered at once.
    assert_eq!(loaded(&setup, &found, &json!({ "model": "m" })), 2);
    // -1 gives the same command line as fitting today, and a memory format
    // that is not passed changes nothing: the same (S-11.3, S-10.29).
    assert_eq!(
        loaded(&setup, &found, &json!({ "model": "m", "gpu_layers": -1 })),
        2
    );
    assert_eq!(
        loaded(
            &setup,
            &found,
            &json!({ "model": "m", "cache_type_k": "nonsense" })
        ),
        2
    );
    assert_eq!(reload_required(&found), false);
    // Another batch size: started again with it.
    assert_eq!(
        loaded(&setup, &found, &json!({ "model": "m", "n_batch": 128 })),
        3
    );
    let args = last_args(&setup);
    assert_eq!(
        given(&args, "--batch-size").as_deref(),
        Some("128"),
        "{args:?}"
    );
    // `reload: true` starts it again even when nothing differs.
    assert_eq!(
        loaded(
            &setup,
            &found,
            &json!({ "model": "m", "n_batch": 128, "reload": true })
        ),
        4
    );
    assert_eq!(
        given(&last_args(&setup), "--batch-size").as_deref(),
        Some("128")
    );
    assert_eq!(reload_required(&found), false);
    finish(setup, gateway);
}

#[test]
fn s10_7_s10_6_a_model_answering_is_not_stopped_and_the_call_keeps_nothing() {
    let control = Control::every_start(Start {
        reply: Reply {
            hold: Some(Hold::BeforeHeaders),
            ..Reply::default()
        },
        ..Start::default()
    });
    let setup = setup("load_route_restart_busy", &control, &[("m", "")], "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let caller = found.clone();
    let chat = thread::spawn(move || {
        let body =
            json!({ "model": "m", "messages": [{"role": "user", "content": "hi"}] }).to_string();
        post(
            caller.port,
            "/v1/chat/completions",
            &[&caller.bearer()],
            &body,
        )
        .unwrap()
        .status
    });
    wait_until("the chat at the model server", || {
        llama::requests(&setup.state)
            .unwrap_or_default()
            .iter()
            .any(|request| request.path() == "/v1/chat/completions")
            .then_some(())
    });
    for body in [
        json!({ "model": "m", "n_batch": 128 }),
        json!({ "model": "m", "reload": true }),
    ] {
        let answer = load(&found, &body);
        assert_eq!(answer.status, 409, "{}", answer.text());
        let error = answer.json().unwrap()["error"].clone();
        assert_eq!(error["code"], "model_busy");
        assert_eq!(
            error["message"],
            "`m` is answering 1 request(s); wait, or unload with force"
        );
    }
    assert_eq!(runs(&setup).len(), 1);
    llama::release(&setup.state).unwrap();
    assert_eq!(chat.join().unwrap(), 200);
    // Nothing was kept: a plain call is what it runs with.
    assert_eq!(reload_required(&found), false);
    assert_eq!(loaded(&setup, &found, &json!({ "model": "m" })), 1);
    finish(setup, gateway);
}

#[test]
fn s10_6_s10_7_a_start_again_that_fails_leaves_the_model_stopped() {
    let control = Control {
        starts: vec![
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
        "load_route_restart_fails",
        &control,
        &[("m", "n_batch = 64\n")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let answer = load(&found, &json!({ "model": "m", "n_batch": 512 }));
    assert_eq!(answer.status, 502, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["error"]["code"], "model_load_failed");
    // Stopped to start it again, it stays stopped.
    wait_for_list(&found, &[]);
    assert_eq!(runs(&setup).len(), 2);
    // The next load starts it with the earlier settings.
    assert_eq!(loaded(&setup, &found, &json!({ "model": "m" })), 3);
    assert_eq!(
        given(&last_args(&setup), "--batch-size").as_deref(),
        Some("64")
    );
    finish(setup, gateway);
}

#[test]
fn s11_18_s10_7_a_changed_template_text_starts_the_model_again() {
    let setup = setup(
        "load_route_restart_template",
        &Control::default(),
        &[("m", "")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let with = |template: &str| json!({ "model": "m", "chat_template": template });
    assert_eq!(loaded(&setup, &found, &with(TEMPLATE)), 2);
    let first = given(&last_args(&setup), "--chat-template-file").unwrap();
    assert_eq!(loaded(&setup, &found, &with(TEMPLATE)), 2);
    // The same file, another text: started again (S-11.3, S-11.18).
    assert_eq!(loaded(&setup, &found, &with(OTHER_TEMPLATE)), 3);
    let second = given(&last_args(&setup), "--chat-template-file").unwrap();
    assert_eq!(first, second);
    assert_eq!(std::fs::read_to_string(&second).unwrap(), OTHER_TEMPLATE);
    finish(setup, gateway);
}

#[test]
fn s9_17_s10_6_the_details_show_what_the_model_would_load_with_now() {
    const SECRET: &str = "env-value-never-shown";
    let setup = setup(
        "model_details_load_settings",
        &Control::default(),
        &[(
            "m",
            &format!(
                "context = 4096\nparallel = 2\ngpu_layers = 5\n\
                 extra_args = [\"--threads\", \"3\"]\nenv = {{ RGW_SECRET_NAME = \"{SECRET}\" }}\n"
            ),
        )],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let details = |found: &Discovery| {
        let answer = gateway_conformance::http::request(
            found.port,
            "GET",
            "/admin/model-info?model=m",
            &[&found.bearer()],
        )
        .unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert!(!answer.text().contains(SECRET), "{}", answer.text());
        answer.json().unwrap()["load_settings"].clone()
    };
    assert_eq!(
        details(&found),
        json!({
            "context": 4096, "gpu_layers": 5, "parallel": 2,
            "extra_args": ["--threads", "3"], "gpus": null, "tensor_split": null,
        })
    );
    // What the last call asked for and keeps (S-10.6, S-11.7).
    loaded(&setup, &found, &json!({ "model": "m", "gpu_layers": "7" }));
    assert_eq!(details(&found)["gpu_layers"], 7);
    loaded(&setup, &found, &json!({ "model": "m", "gpu_layers": -1 }));
    assert_eq!(details(&found)["gpu_layers"], -1);
    loaded(&setup, &found, &json!({ "model": "m" }));
    assert_eq!(details(&found)["gpu_layers"], "auto");
    assert!(!log(&setup.home).contains(SECRET));
    finish(setup, gateway);
}

#[test]
fn s11_3_s10_7_an_apply_leaving_the_start_the_same_needs_no_reload() {
    let setup = setup(
        "reload_required_by_command_line",
        &Control::default(),
        &[("m", "gpu_layers = -1\n")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    // "auto" starts the model server as -1 does today (S-10.29).
    let mut edited = config(&found);
    edited["local_model"][0]["gpu_layers"] = json!("auto");
    edited["local_model"][0]["cache_type_v"] = json!("nonsense");
    stage_and_apply(&found, &edited);
    assert_eq!(reload_required(&found), false);
    // Another batch size changes the start (S-11.9).
    edited["local_model"][0]["n_batch"] = json!(128);
    stage_and_apply(&found, &edited);
    assert_eq!(reload_required(&found), true);
    assert_eq!(runs(&setup).len(), 1);
    finish(setup, gateway);
}
