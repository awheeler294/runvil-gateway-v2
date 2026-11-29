//! Milestone 19.5 (feature 12): chat templates at load, from outside. A
//! model's `chat_template` is written to
//! `<home>/.runvil/runtime/chat-templates/override-<name>-<h>.jinja`,
//! passed as `--chat-template-file` in place of `chat_template_file`, and
//! deleted when the model stops (S-11.18); a template that cannot be used
//! refuses the load before any model is unloaded to make room and before a
//! model server starts, and does not stop start-up (S-11.21); and
//! `POST /admin/validate-chat-template` checks one without loading
//! anything (S-11.20, S-11.22).

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use gateway_conformance::TestHome;
use gateway_conformance::http::{post, post_shutdown};
use gateway_fakes::llama::Control;
use serde_json::{Value, json};

use super::tests::{
    finish, get, launch, runs, setup, toml_path, wait_for_list, wait_for_log, wait_for_runs,
};

/// The template file of a model named `m`: `<h>` is the first 8 hex
/// digits of the SHA-256 of `m`.
fn written(home: &TestHome) -> PathBuf {
    home.home()
        .join(".runvil")
        .join("runtime")
        .join("chat-templates")
        .join("override-m-62c66a7a.jinja")
}

/// The value given with `option` in `args`, `/` for `\`.
fn given(args: &[String], option: &str) -> Option<String> {
    let at = args.iter().position(|arg| arg == option)?;
    args.get(at + 1).map(|value| value.replace('\\', "/"))
}

/// The load route's answer for `model`: its status and body.
fn load(port: u16, bearer: &str, model: &str) -> (u16, Value) {
    let body = json!({ "model": model }).to_string();
    let answer = post(port, "/admin/load-model", &[bearer], &body).unwrap();
    (answer.status, answer.json().unwrap())
}

#[test]
fn s11_18_s11_19_a_chat_template_is_written_passed_and_deleted_when_the_model_stops() {
    // `chat_template_file` names a file in the home folder (D-143).
    let setup = setup(
        "a_chat_template_is_written_and_deleted",
        &Control::default(),
        &[(
            "m",
            "chat_template = '''{{ messages }}'''\nchat_template_file = \"~/own.jinja\"\n",
        )],
        "",
    );
    let own = setup.home.home().join("own.jinja");
    fs::write(&own, "{{ own }}").unwrap();
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let file = written(&setup.home);
    assert_eq!(fs::read_to_string(&file).unwrap(), "{{ messages }}");
    let args = &runs(&setup)[0].args.argv;
    // The written file, in place of `chat_template_file`'s.
    assert_eq!(
        given(args, "--chat-template-file"),
        Some(toml_path(&file)),
        "{args:?}"
    );
    assert_eq!(
        args.iter()
            .filter(|arg| *arg == "--chat-template-file")
            .count(),
        1
    );
    // Unloading deletes it; never the file the settings name.
    let body = json!({ "model": "m" }).to_string();
    let unloaded = post(found.port, "/admin/unload-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(unloaded.status, 200, "{}", unloaded.text());
    assert!(!file.exists());
    assert_eq!(fs::read_to_string(&own).unwrap(), "{{ own }}");
    // The next load writes it again; the Gateway stopping deletes it.
    let (status, answer) = load(found.port, &found.bearer(), "m");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(fs::read_to_string(&file).unwrap(), "{{ messages }}");
    wait_for_runs(&setup, 2);
    let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
    assert_eq!(answer.status, 202);
    let finished = gateway.wait(Duration::from_secs(30)).unwrap();
    assert!(finished.status.success());
    assert!(!file.exists());
    assert!(own.exists());
    setup.home.remove().unwrap();
}

#[test]
fn s11_21_s11_20_a_template_that_cannot_be_used_refuses_the_load_before_room_is_made() {
    let setup = setup(
        "a_template_that_cannot_be_used",
        &Control::default(),
        &[
            ("good", ""),
            ("bad", "chat_template = '''{% include 'x' %}'''\n"),
        ],
        "",
    );
    let (gateway, found) = launch(&setup);
    let message = "The chat template given for 'bad' can't be used: Line 1: 'include' can't be used: \
        llama-server's template engine doesn't support it (only set, if, for, macro, call, filter, \
        break, continue, and generation).";
    // Start-up goes on; only that model's load is refused, at error level.
    wait_for_list(&found, &["good"]);
    let log = wait_for_log(&setup.home, message);
    assert!(
        log.lines()
            .any(|line| line.contains(" ERROR ") && line.contains(message)),
        "{log}"
    );
    let (status, answer) = load(found.port, &found.bearer(), "bad");
    assert_eq!(status, 400, "{answer}");
    assert_eq!(answer["error"]["type"], "invalid_request_error");
    assert_eq!(answer["error"]["code"], "invalid_chat_template");
    assert_eq!(answer["error"]["message"], message);
    // Nothing was unloaded to make room, and no model server started for
    // it; its state is unchanged.
    assert_eq!(runs(&setup).len(), 1);
    let list = get(&found, "/v1/models");
    let ids: Vec<&str> = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|model| model["id"].as_str())
        .collect();
    assert_eq!(ids, ["good"], "{list}");
    let progress = get(&found, "/admin/load-progress?model=bad");
    assert_eq!(progress["phase"], "unloaded", "{progress}");
    assert!(
        !setup
            .home
            .home()
            .join(".runvil/runtime/chat-templates")
            .exists()
    );
    finish(setup, gateway);
}

#[test]
fn s11_21_s11_18_a_template_named_in_extra_args_wins_and_is_not_checked() {
    let setup = setup(
        "a_template_named_in_extra_args_wins",
        &Control::default(),
        &[(
            "m",
            "chat_template = '''{% include 'x' %}'''\n\
             extra_args = [\"--chat-template\", \"chatml\"]\n",
        )],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let args = &runs(&setup)[0].args.argv;
    assert_eq!(given(args, "--chat-template"), Some("chatml".to_owned()));
    assert!(
        !args.iter().any(|arg| arg == "--chat-template-file"),
        "{args:?}"
    );
    assert!(!written(&setup.home).exists());
    finish(setup, gateway);
}

/// `POST /admin/validate-chat-template` with `body` and `headers`: its
/// status and body.
fn validate(port: u16, headers: &[&str], body: &str) -> (u16, Value) {
    let answer = post(port, "/admin/validate-chat-template", headers, body).unwrap();
    let status = answer.status;
    (status, answer.json().unwrap_or(Value::Null))
}

#[test]
fn s11_22_s11_20_the_template_check_route_answers_without_loading_anything() {
    let setup = setup(
        "the_template_check_route",
        &Control::default(),
        &[("m", "")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let key = found.bearer();
    let check = |body: &str| validate(found.port, &[&key], body);
    let passes = json!({"valid": true, "error": null});
    for body in [
        json!({"template": "{% for m in messages %}{{ m.content }}{% endfor %}"}),
        json!({"template": "   "}),
        json!({"template": null}),
        json!({}),
    ] {
        assert_eq!(check(&body.to_string()), (200, passes.clone()), "{body}");
    }
    assert_eq!(
        check(&json!({"template": "{% if x %}\n{% endif %}{% endif %}"}).to_string()),
        (
            200,
            json!({"valid": false, "error": "Line 2: syntax error: unknown statement endif"})
        )
    );
    let (status, answer) = check(&json!({"template": "{% with a = 1 %}{% endwith %}"}).to_string());
    assert_eq!(status, 200);
    assert_eq!(answer["valid"], false);
    assert!(
        answer["error"]
            .as_str()
            .unwrap()
            .starts_with("Line 1: 'with' can't be used"),
        "{answer}"
    );
    // Not JSON, and `template` not text.
    let (status, answer) = check("{not json");
    assert_eq!(status, 400, "{answer}");
    assert_eq!(answer["error"]["code"], "malformed_request");
    let (status, answer) = check(&json!({"template": 4}).to_string());
    assert_eq!(status, 400, "{answer}");
    assert_eq!(answer["error"]["code"], "malformed_request");
    assert_eq!(answer["error"]["message"], "`template` must be a string");
    // Above 524,288 bytes; exactly that many passes.
    let (status, answer) = check(&json!({"template": "a".repeat(524_289)}).to_string());
    assert_eq!(status, 422, "{answer}");
    assert_eq!(answer["error"]["type"], "invalid_request_error");
    assert_eq!(answer["error"]["code"], "chat_template_too_large");
    assert_eq!(
        answer["error"]["message"],
        "Chat template exceeds the 524288-byte limit."
    );
    assert_eq!(
        check(&json!({"template": "a".repeat(524_288)}).to_string()),
        (200, passes)
    );
    // The key is needed (S-3.2).
    let (status, _) = validate(found.port, &[], &json!({"template": ""}).to_string());
    assert_eq!(status, 401);
    // Nothing was loaded or started.
    assert_eq!(runs(&setup).len(), 1);
    finish(setup, gateway);
}
