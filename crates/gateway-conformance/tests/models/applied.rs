//! Part 26f: an applied edit taking effect while the Gateway runs (S-2.9
//! step 4), seen from outside with the stand-in model server (never a real
//! model): a new `[[local_model]]` entry loads at once, a changed one shows
//! `reload_required` and keeps running (S-10.7, S-9.7), a removed one is
//! unloaded once its reply ends (S-10.27), a profile an apply added can be
//! switched to (C-7.3), and a smaller request limit holds from the next
//! request (S-2.29).

use std::fmt::Write as _;
use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{RawResponse, exchange, post};
use gateway_fakes::llama::{self, Control, Hold, Reply};
use serde_json::{Value, json};

use super::tests::{finish, get, launch, model_file, setup, toml_path, wait_for_list, wait_until};

/// `method path` with the key and the JSON `body`.
pub(super) fn send(found: &Discovery, method: &str, path: &str, body: &str) -> RawResponse {
    let port = found.port;
    let mut text = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\n",
        found.bearer()
    );
    write!(
        text,
        "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    exchange(port, &text).unwrap()
}

/// `path` with `?revision=` the settings' revision now (E-1.2).
pub(super) fn revised(found: &Discovery, path: &str) -> String {
    let revision = get(found, "/admin/config-dirty")["revision"].clone();
    format!("{path}?revision={}", revision.as_str().unwrap())
}

/// Stages `config` and applies it; the apply's answer.
pub(super) fn stage_and_apply(found: &Discovery, config: &Value) -> Value {
    let body = json!({ "config": config }).to_string();
    let staged = send(found, "PUT", &revised(found, "/admin/config"), &body);
    assert_eq!(staged.status, 200, "{}", staged.text());
    let applied = send(found, "POST", &revised(found, "/admin/config-apply"), "");
    assert_eq!(applied.status, 200, "{}", applied.text());
    let mut applied = applied.json().unwrap();
    // The new revision (E-1.1); the rest is S-2.9's answer.
    let revision = applied.as_object_mut().unwrap().remove("revision");
    assert!(revision.is_some_and(|revision| revision.is_string()));
    applied
}

/// The settings file's `config`.
pub(super) fn config(found: &Discovery) -> Value {
    get(found, "/admin/config")["config"].clone()
}

/// `name`'s row of `GET /admin/library`.
fn library_row(found: &Discovery, name: &str) -> Option<Value> {
    get(found, "/admin/library")["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == json!(name))
        .cloned()
}

/// `POST /admin/load-model` for `name`, with `reload`.
fn load(found: &Discovery, name: &str, reload: bool) -> RawResponse {
    let body = json!({ "model": name, "reload": reload }).to_string();
    post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap()
}

#[test]
fn s2_9_an_applied_entry_loads_at_once_without_a_restart() {
    // runvil-gateway#24: an added model could not be loaded until a restart.
    // https://github.com/cppalliance/runvil-gateway/issues/24
    let setup = setup("s2_9_applied_entry_loads", &Control::default(), &[], "");
    let (gateway, found) = launch(&setup);
    let file = model_file(&setup.home, "added");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, b"GGUF for the fake").unwrap();
    let mut edited = config(&found);
    edited["local_model"] = json!([{
        "name": "added", "source": toml_path(&file), "context": 8192
    }]);
    let answer = stage_and_apply(&found, &edited);
    assert_eq!(
        answer,
        json!({"applied": true, "reloaded": true, "restart_required": false})
    );
    let loaded = load(&found, "added", false);
    assert_eq!(loaded.status, 200, "{}", loaded.text());
    wait_for_list(&found, &["added"]);
    finish(setup, gateway);
}

#[test]
fn s10_7_s9_7_a_changed_context_shows_reload_required_and_keeps_running() {
    let setup = setup(
        "s10_7_changed_context",
        &Control::default(),
        &[("m", "context = 8192")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    assert_eq!(library_row(&found, "m").unwrap()["reload_required"], false);
    let mut edited = config(&found);
    edited["local_model"][0]["context"] = json!(4096);
    let answer = stage_and_apply(&found, &edited);
    assert_eq!(
        answer,
        json!({"applied": true, "reloaded": true, "restart_required": false})
    );
    // Still running with the old settings, and showing it.
    let row = library_row(&found, "m").unwrap();
    assert_eq!(row["state"], "ready", "{row}");
    assert_eq!(row["reload_required"], true, "{row}");
    assert_eq!(super::tests::runs(&setup).len(), 1);
    // Loaded again: the new settings run and the flag clears.
    let loaded = load(&found, "m", true);
    assert_eq!(loaded.status, 200, "{}", loaded.text());
    assert_eq!(library_row(&found, "m").unwrap()["reload_required"], false);
    assert_eq!(super::tests::runs(&setup).len(), 2);
    finish(setup, gateway);
}

#[test]
fn s10_27_s2_9_a_removed_entry_is_unloaded_once_its_reply_ends() {
    let control = Control::every_start(llama::Start {
        reply: Reply {
            hold: Some(Hold::BeforeHeaders),
            ..Reply::default()
        },
        ..llama::Start::default()
    });
    let setup = setup(
        "s10_27_removed_entry",
        &control,
        &[("m", "context = 8192")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let caller = found.clone();
    let chat = thread::spawn(move || {
        let body =
            json!({"model": "m", "messages": [{"role": "user", "content": "hi"}]}).to_string();
        post(
            caller.port,
            "/v1/chat/completions",
            &[&caller.bearer()],
            &body,
        )
        .unwrap()
        .status
    });
    wait_until("the chat reaching the model server", || {
        llama::requests(&setup.state)
            .unwrap_or_default()
            .iter()
            .any(|request| request.path() == "/v1/chat/completions")
            .then_some(())
    });
    let mut edited = config(&found);
    edited["local_model"] = json!([]);
    edited["profile"][0]["models"] = json!([]);
    let answer = stage_and_apply(&found, &edited);
    // The running profile's list waits for the next start (S-2.9).
    assert_eq!(
        answer,
        json!({"applied": true, "reloaded": true, "restart_required": true})
    );
    // A new request no longer finds it, while the one in flight goes on.
    let (sent, answered) = std::sync::mpsc::channel();
    let caller = found.clone();
    thread::spawn(move || {
        let body =
            json!({"model": "m", "messages": [{"role": "user", "content": "hi"}]}).to_string();
        let answer = post(
            caller.port,
            "/v1/chat/completions",
            &[&caller.bearer()],
            &body,
        );
        let _ = sent.send(answer.map(|answer| (answer.status, answer.text())));
    });
    let (status, text) = answered
        .recv_timeout(Duration::from_secs(10))
        .expect("a new chat to a removed model was not answered at once")
        .unwrap();
    assert_eq!(status, 404, "{text}");
    assert!(text.contains("model_not_found"), "{text}");
    // Answering: not stopped meanwhile.
    thread::sleep(Duration::from_millis(300));
    assert_eq!(
        get(&found, "/v1/models")["data"].as_array().unwrap().len(),
        1
    );
    llama::release(&setup.state).unwrap();
    assert_eq!(chat.join().unwrap(), 200);
    wait_for_list(&found, &[]);
    let started = Instant::now();
    while library_row(&found, "m").is_some() {
        assert!(started.elapsed() < Duration::from_secs(30), "still listed");
        thread::sleep(Duration::from_millis(50));
    }
    let loaded = load(&found, "m", false);
    assert_eq!(loaded.status, 404, "{}", loaded.text());
    finish(setup, gateway);
}

#[test]
fn c7_3_s2_9_a_profile_added_by_apply_can_be_switched_to() {
    let setup = setup("c7_3_added_profile", &Control::default(), &[], "");
    let (gateway, found) = launch(&setup);
    let mut edited = config(&found);
    let mut profiles = edited["profile"].as_array().unwrap().clone();
    profiles.push(json!({"name": "more", "models": []}));
    edited["profile"] = Value::Array(profiles);
    let answer = stage_and_apply(&found, &edited);
    assert_eq!(
        answer,
        json!({"applied": true, "reloaded": true, "restart_required": false})
    );
    let listed = get(&found, "/admin/profiles");
    assert_eq!(listed["profiles"], json!(["default", "more"]), "{listed}");
    let body = json!({"name": "more"}).to_string();
    let switched = post(
        found.port,
        "/admin/switch-profile",
        &[&found.bearer()],
        &body,
    )
    .unwrap();
    assert_eq!(switched.status, 200, "{}", switched.text());
    assert_eq!(switched.json().unwrap()["restart_required"], true);
    finish(setup, gateway);
}

#[test]
fn s2_29_s2_9_a_smaller_request_limit_holds_from_the_next_request() {
    let setup = setup("s2_29_applied_limit", &Control::default(), &[], "");
    let (gateway, found) = launch(&setup);
    let mut edited = config(&found);
    edited["server"]["max_request_mb"] = json!(1);
    let answer = stage_and_apply(&found, &edited);
    assert_eq!(
        answer,
        json!({"applied": true, "reloaded": true, "restart_required": false})
    );
    assert_eq!(
        get(&found, "/admin/config")["settings"]["server.max_request_mb"]["value"],
        1
    );
    let big = format!(
        "{{\"model\": \"x\", \"pad\": \"{}\"}}",
        "a".repeat(2 * 1024 * 1024)
    );
    let answer = post(found.port, "/v1/chat/completions", &[&found.bearer()], &big).unwrap();
    assert_eq!(answer.status, 413, "{}", answer.text());
    finish(setup, gateway);
}

/// `GET /admin/config-pending`'s rows, by path: each row's `applies`.
fn pending_applies(found: &Discovery) -> Value {
    let pending = get(found, "/admin/config-pending");
    let rows = pending["changes"].as_array().cloned().unwrap_or_default();
    let mut by_path = serde_json::Map::new();
    for row in rows {
        by_path.insert(
            row["path"].as_str().unwrap().to_owned(),
            row["applies"].clone(),
        );
    }
    json!({"rows": by_path, "restart_required": pending["restart_required"]})
}

#[test]
fn s11_1_s2_9_list_fields_take_effect_at_apply_without_reload_required() {
    let setup = setup(
        "s11_1_list_fields_at_apply",
        &Control::default(),
        &[("m", "context = 8192\ndescription = \"old words\"")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let mut edited = config(&found);
    edited["local_model"][0]["description"] = json!("new words");
    edited["local_model"][0]["max_output"] = json!(512);
    let body = json!({ "config": edited }).to_string();
    assert_eq!(
        send(&found, "PUT", &revised(&found, "/admin/config"), &body).status,
        200
    );
    assert_eq!(
        pending_applies(&found),
        json!({
            "rows": {"local_model.m.description": "apply", "local_model.m.max_output": "apply"},
            "restart_required": false
        })
    );
    let applied = send(&found, "POST", &revised(&found, "/admin/config-apply"), "");
    let mut applied = applied.json().unwrap();
    assert!(
        applied
            .as_object_mut()
            .unwrap()
            .remove("revision")
            .is_some()
    );
    assert_eq!(
        applied,
        json!({"applied": true, "reloaded": true, "restart_required": false})
    );
    let list = get(&found, "/v1/models");
    assert_eq!(list["data"][0]["description"], "new words", "{list}");
    assert_eq!(list["data"][0]["max_output"], 512, "{list}");
    assert_eq!(library_row(&found, "m").unwrap()["reload_required"], false);
    finish(setup, gateway);
}

#[test]
fn s2_8_s2_6_s2_9_what_waits_for_a_restart_says_so_in_the_review_and_config() {
    let setup = setup("s2_8_not_yet_live", &Control::default(), &[], "");
    let (gateway, found) = launch(&setup);
    let settings = get(&found, "/admin/config")["settings"].clone();
    // Scan folders take effect at apply since 16.45 (S-19.15).
    assert_eq!(settings["local.scan_dirs"]["applies"], "apply");
    assert_eq!(settings["server.lan_access"]["applies"], "next_start");
    assert_eq!(settings["server.lan_port"]["applies"], "next_start");
    let mut edited = config(&found);
    // Only staged and written: nothing listens on it in this build.
    edited["server"]["lan_port"] = json!(18_093);
    let body = json!({ "config": edited }).to_string();
    let staged = send(&found, "PUT", &revised(&found, "/admin/config"), &body);
    assert_eq!(staged.status, 200, "{}", staged.text());
    assert_eq!(
        pending_applies(&found),
        json!({"rows": {"server.lan_port": "next_start"}, "restart_required": true})
    );
    let applied = send(&found, "POST", &revised(&found, "/admin/config-apply"), "");
    let mut applied = applied.json().unwrap();
    assert!(
        applied
            .as_object_mut()
            .unwrap()
            .remove("revision")
            .is_some()
    );
    assert_eq!(
        applied,
        json!({"applied": true, "reloaded": false, "restart_required": true})
    );
    finish(setup, gateway);
}
