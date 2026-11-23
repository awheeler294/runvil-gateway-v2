//! Part 26d: staging an edit with `PUT /admin/config` (S-2.7), reviewing
//! it with `GET /admin/config-pending` and `GET /admin/config-dirty`
//! (S-2.8) and reverting it with `POST /admin/config-revert` (S-2.10).
//! Seen from outside: the answers, the files in the temporary home and the
//! log. Nothing is ever applied here (S-2.9 is part 26e), so `gateway.toml`
//! never changes. The cross-site check covers these routes too
//! (`security.rs`' list of routes that change something, S-3.18).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
use gateway_conformance::http::{RawResponse, exchange, request};
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome};
use serde_json::{Value, json};

pub(super) use super::revisions::{bare, revised};

/// The Gateway's key, written in the file.
pub(super) const KEY: &str = "staging-test-key-0123456789";

/// The settings file of every test here, with `more` after it.
pub(super) fn file(more: &str) -> String {
    format!(
        "# The owner's comment.\nconfig-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"{KEY}\"\n\n\
         [local]\nmax_loaded_models = 1 # one at a time\n\n[hf]\nbase_url = \"{NO_HF}\"\n{more}"
    )
}

/// A new home for `test` with the settings file `written`.
pub(super) fn home_with(test: &str, written: &str) -> TestHome {
    let home = TestHome::new(test).unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(&settings, written).unwrap();
    home
}

/// A Gateway in a new home for `test` with the settings file `written`.
pub(super) fn start(test: &str, written: &str) -> (TestHome, RunningGateway, Discovery) {
    let home = home_with(test, written);
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    (home, gateway, found)
}

/// `method path` with the key and, when given, a JSON `body`.
pub(super) fn send(found: &Discovery, method: &str, path: &str, body: Option<&str>) -> RawResponse {
    let port = found.port;
    let mut text = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\n",
        found.bearer()
    );
    match body {
        Some(body) => write!(
            text,
            "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap(),
        None => text.push_str("Content-Length: 0\r\n\r\n"),
    }
    exchange(port, &text).unwrap()
}

/// `PUT /admin/config` with `config`, at the revision now (E-1.2).
pub(super) fn stage(found: &Discovery, config: &Value) -> RawResponse {
    let body = json!({"config": config}).to_string();
    send(found, "PUT", &revised(found, "/admin/config"), Some(&body))
}

/// `GET path` with the key, as JSON.
pub(super) fn get(found: &Discovery, path: &str) -> Value {
    let answer = request(found.port, "GET", path, &[&found.bearer()]).unwrap();
    assert_eq!(answer.status, 200, "{path}: {}", answer.text());
    answer.json().unwrap()
}

/// The settings file's `config`, as `GET /admin/config` shows it.
pub(super) fn config(found: &Discovery) -> Value {
    get(found, "/admin/config")["config"].clone()
}

/// The error envelope's status, code and message of `answer`.
pub(super) fn refusal(answer: &RawResponse) -> (u16, String, String) {
    let body = answer.json().unwrap();
    (
        answer.status,
        body["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        body["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    )
}

/// `gateway.toml.next` beside the settings file of `home`.
pub(super) fn next(home: &TestHome) -> PathBuf {
    settings_path(home).with_file_name("gateway.toml.next")
}

/// `gateway.secrets.toml.next` beside the settings file of `home`.
pub(super) fn next_keys(home: &TestHome) -> PathBuf {
    settings_path(home).with_file_name("gateway.secrets.toml.next")
}

/// Whether anything is staged, as `GET /admin/config-dirty` says.
pub(super) fn dirty(found: &Discovery) -> bool {
    get(found, "/admin/config-dirty")["dirty"] == true
}

/// Every file under `folder`, with its bytes.
pub(super) fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files(&path));
        } else if let Ok(bytes) = fs::read(&path) {
            found.push((path, bytes));
        }
    }
    found
}

/// Whether `bytes` hold `text`.
pub(super) fn holds(bytes: &[u8], text: &str) -> bool {
    bytes
        .windows(text.len())
        .any(|window| window == text.as_bytes())
}

pub(super) fn finish(home: TestHome, gateway: RunningGateway) {
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s2_7_a_staged_edit_changes_nothing_until_applied() {
    let text = file("");
    let (home, gateway, found) = start("s2_7_a_staged_edit_changes_nothing_until_applied", &text);
    let mut edited = config(&found);
    edited["local"]["max_loaded_models"] = json!(2);
    let answer = stage(&found, &edited);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        bare(answer.json().unwrap()),
        json!({"staged": [next(&home).display().to_string()]})
    );
    // The file, `config` and the value in effect are as they were.
    assert_eq!(fs::read_to_string(settings_path(&home)).unwrap(), text);
    let read = get(&found, "/admin/config");
    assert_eq!(read["config"]["local"]["max_loaded_models"], 1);
    assert_eq!(read["settings"]["local.max_loaded_models"]["value"], 1);
    // The staged file keeps the owner's comments.
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.starts_with("# The owner's comment.\n"), "{staged}");
    assert!(
        staged.contains("max_loaded_models = 2 # one at a time\n"),
        "{staged}"
    );
    assert!(!next_keys(&home).exists());
    finish(home, gateway);
}

#[test]
fn s2_7_s2_5_s2_11_refusals_come_in_the_spec_order_and_stage_nothing() {
    let (home, gateway, found) =
        start("s2_7_s2_5_s2_11_refusals_come_in_the_spec_order", &file(""));
    let good = config(&found);
    // Every refusal at once: `active_profile` is said first (S-2.5).
    let mut edited = good.clone();
    edited["active_profile"] = json!("default");
    edited["server"]["bind"] = json!("0.0.0.0:0");
    edited["local"]["max_loaded_models"] = json!(-1);
    let (status, code, message) = refusal(&stage(&found, &edited));
    assert_eq!((status, code.as_str()), (422, "config_write_rejected"));
    assert!(message.contains("active_profile"), "{message}");
    // Then a hand-edit-only setting (S-2.11).
    edited.as_object_mut().unwrap().remove("active_profile");
    edited["server"]["api_key"] = json!("a-new-key-typed-here");
    assert_eq!(
        refusal(&stage(&found, &edited)),
        (
            422,
            "config_write_rejected".to_owned(),
            "these settings can only be changed by editing gateway.toml: server.bind, server.api_key".to_owned()
        )
    );
    // Then the checks (S-2.4).
    let mut edited = good;
    edited["local"]["max_loaded_models"] = json!(-1);
    let (status, code, message) = refusal(&stage(&found, &edited));
    assert_eq!((status, code.as_str()), (422, "config_write_rejected"));
    assert!(message.starts_with("in config file "), "{message}");
    assert!(
        message.contains("1 problem(s): local.max_loaded_models"),
        "{message}"
    );
    assert!(!dirty(&found));
    assert!(!next(&home).exists() && !next_keys(&home).exists());
    let log = fs::read_to_string(log_path(&home)).unwrap_or_default();
    assert!(!log.contains("a-new-key-typed-here"), "{log}");
    finish(home, gateway);
}

#[test]
fn s2_4_every_problem_is_in_one_422() {
    let (home, gateway, found) = start("s2_4_every_problem_is_in_one_422", &file(""));
    let mut edited = config(&found);
    edited["timeouts"] = json!({"load_stall_seconds": 0, "stream_stall_seconds": 0});
    edited["endpoint"] = json!([{"id": "e", "protocol": "openai", "base_url": "https://e.example/v1", "api_key": "***"}]);
    let (status, code, message) = refusal(&stage(&found, &edited));
    assert_eq!((status, code.as_str()), (422, "config_write_rejected"));
    assert!(message.contains("3 problem(s)"), "{message}");
    assert!(
        message.contains("timeouts.load_stall_seconds must be at least 1"),
        "{message}"
    );
    assert!(
        message.contains("timeouts.stream_stall_seconds must be at least 1"),
        "{message}"
    );
    assert!(
        message.contains("endpoint.e.api_key: there is no saved key to keep"),
        "{message}"
    );
    finish(home, gateway);
}

#[test]
fn s2_7_staging_again_replaces_the_staged_edit_and_survives_a_restart() {
    let test = "s2_7_staging_again_replaces_the_staged_edit";
    let (home, gateway, found) = start(test, &file(""));
    let mut edited = config(&found);
    edited["local"]["max_loaded_models"] = json!(2);
    assert_eq!(stage(&found, &edited).status, 200);
    edited["local"]["max_loaded_models"] = json!(3);
    assert_eq!(stage(&found, &edited).status, 200);
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains("max_loaded_models = 3"), "{staged}");
    gateway.kill().unwrap();
    // After a restart the edit is still staged, and still not applied.
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    assert!(dirty(&found));
    let pending = get(&found, "/admin/config-pending");
    assert_eq!(pending["config"]["local"]["max_loaded_models"], 3);
    assert_eq!(config(&found)["local"]["max_loaded_models"], 1);
    finish(home, gateway);
}

#[test]
fn s2_7_a_typed_key_is_in_no_file_answer_or_log_line() {
    const MARKER: &str = "sk-staging-marker-0f9e8d7c6b5a";
    let more = "\n[[endpoint]]\nid = \"openai\"\nprotocol = \"openai\"\nbase_url = \"https://api.openai.example/v1\"\n";
    let (home, gateway, found) = start(
        "s2_7_a_typed_key_is_in_no_file_answer_or_log_line",
        &file(more),
    );
    let mut edited = config(&found);
    edited["endpoint"][0]["api_key"] = json!(MARKER);
    let mut answers = Vec::new();
    let staged = stage(&found, &edited);
    assert_eq!(staged.status, 200, "{}", staged.text());
    answers.push(staged.text());
    assert!(next_keys(&home).is_file());
    for path in [
        "/admin/config",
        "/admin/config-pending",
        "/admin/config-dirty",
    ] {
        answers.push(
            request(found.port, "GET", path, &[&found.bearer()])
                .unwrap()
                .text(),
        );
    }
    let pending = get(&found, "/admin/config-pending");
    assert_eq!(pending["config"]["endpoint"][0]["api_key"], "***");
    // Staged again with "***", the typed key is kept.
    let mut again = pending["config"].clone();
    again["local"]["max_loaded_models"] = json!(2);
    let staged = stage(&found, &again);
    assert_eq!(staged.status, 200, "{}", staged.text());
    answers.push(staged.text());
    answers.push(send(&found, "POST", "/admin/config-revert", None).text());
    gateway.kill().unwrap();
    for answer in &answers {
        assert!(!answer.contains(MARKER), "{answer}");
    }
    for (path, bytes) in files(home.root()) {
        assert!(!holds(&bytes, MARKER), "the key is in {}", path.display());
    }
    let log = fs::read_to_string(log_path(&home)).unwrap_or_default();
    assert!(!log.contains(MARKER), "{log}");
    home.remove().unwrap();
}

#[test]
fn s2_8_review_and_dirty_answers() {
    let (home, gateway, found) = start("s2_8_review_and_dirty_answers", &file(""));
    assert_eq!(
        bare(get(&found, "/admin/config-pending")),
        json!({"pending": false, "config": null, "changes": [], "restart_required": false,
               "profile": {"active_profile": null}, "file_changed_since_staged": false})
    );
    assert_eq!(
        bare(get(&found, "/admin/config-dirty")),
        json!({"dirty": false, "files": [], "sections": []})
    );
    let mut edited = config(&found);
    edited["local"]["max_loaded_models"] = json!(2);
    edited["stt"] = json!({"window_seconds": 20});
    assert_eq!(stage(&found, &edited).status, 200);
    let pending = get(&found, "/admin/config-pending");
    assert_eq!(pending["pending"], true);
    assert_eq!(pending["restart_required"], true);
    assert_eq!(
        pending["changes"],
        json!([
            {"path": "local.max_loaded_models", "running": 1, "pending": 2, "applies": "next_load", "staged_by": {"kind": "gateway_key", "name": null, "via": "admin_api"}, "restart_required": false, "needs_secret": false},
            {"path": "stt.window_seconds", "running": 15, "pending": 20, "applies": "next_start", "staged_by": {"kind": "gateway_key", "name": null, "via": "admin_api"}, "restart_required": true, "needs_secret": false}
        ])
    );
    assert_eq!(
        bare(get(&found, "/admin/config-dirty")),
        json!({"dirty": true, "files": [settings_path(&home).display().to_string()],
               "sections": ["local", "stt"]})
    );
    finish(home, gateway);
}

#[test]
fn s2_10_revert_deletes_only_staged_files() {
    let text = file("");
    let (home, gateway, found) = start("s2_10_revert_deletes_only_staged_files", &text);
    let state = settings_path(&home).with_file_name("gateway.state.toml");
    let state_text = fs::read_to_string(&state).ok();
    let mut edited = config(&found);
    edited["hf"]["token"] = json!("hf_a_typed_token_for_revert");
    assert_eq!(stage(&found, &edited).status, 200);
    assert!(next(&home).is_file() && next_keys(&home).is_file());
    let answer = send(&found, "POST", "/admin/config-revert", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        bare(answer.json().unwrap()),
        json!({"reverted": [next(&home).display().to_string(), next_keys(&home).display().to_string()]})
    );
    assert!(!next(&home).exists() && !next_keys(&home).exists());
    assert_eq!(fs::read_to_string(settings_path(&home)).unwrap(), text);
    assert_eq!(fs::read_to_string(&state).ok(), state_text);
    // Nothing staged: nothing deleted.
    let answer = send(&found, "POST", "/admin/config-revert", None);
    assert_eq!(bare(answer.json().unwrap()), json!({"reverted": []}));
    assert!(!dirty(&found));
    finish(home, gateway);
}

#[test]
fn s11_15_s11_21_s11_24_s2_7_staged_model_checks() {
    let more = "\n[[local_model]]\nname = \"m\"\nsource = \"Qwen/Qwen3-4B-GGUF:Q4_K_M\"\n";
    let (home, gateway, found) =
        start("s11_15_s11_21_s11_24_s2_7_staged_model_checks", &file(more));
    let good = config(&found);
    // A managed option in a staged list (S-11.15).
    let mut edited = good.clone();
    edited["local_model"][0]["extra_args"] = json!(["--port", "9999"]);
    let (status, code, message) = refusal(&stage(&found, &edited));
    assert_eq!(
        (status, code.as_str()),
        (422, "config_write_rejected"),
        "{message}"
    );
    assert!(message.contains("local_model \"m\": "), "{message}");
    // A template the model server cannot use (S-11.21, S-11.20).
    let mut edited = good.clone();
    edited["local_model"][0]["chat_template"] = json!("{% if x %}{% endfor %}");
    let (status, code, message) = refusal(&stage(&found, &edited));
    assert_eq!(
        (status, code.as_str()),
        (422, "config_write_rejected"),
        "{message}"
    );
    assert!(
        message.contains("local_model \"m\": Chat template can't be used: Line 1"),
        "{message}"
    );
    // A model's `env` is changed by hand only (S-11.24).
    let mut edited = good;
    edited["local_model"][0]["env"] = json!({"LLAMA_ARG_THREADS": "4"});
    assert_eq!(
        refusal(&stage(&found, &edited)),
        (
            422,
            "config_write_rejected".to_owned(),
            "these settings can only be changed by editing gateway.toml: local_model.m.env"
                .to_owned()
        )
    );
    assert!(!dirty(&found));
    finish(home, gateway);
}

#[test]
fn s10_32_a_staged_profile_over_the_limit_is_accepted() {
    let more = "\n[[local_model]]\nname = \"a\"\nsource = \"Qwen/Qwen3-4B-GGUF:Q4_K_M\"\n\n\
                [[local_model]]\nname = \"b\"\nsource = \"Qwen/Qwen3-4B-GGUF:Q8_0\"\n";
    let (home, gateway, found) = start(
        "s10_32_a_staged_profile_over_the_limit_is_accepted",
        &file(more),
    );
    let mut edited = config(&found);
    edited["profile"] = json!([{"name": "both", "models": ["a", "b"]}]);
    let answer = stage(&found, &edited);
    assert_eq!(answer.status, 200, "{}", answer.text());
    finish(home, gateway);
}

#[test]
fn s2_17_s2_2_s2_7_values_a_variable_decides_are_refused() {
    let home = home_with("s2_17_s2_2_s2_7_values_a_variable_decides", &file(""));
    let hf_home = home.root().join("hf-home");
    fs::create_dir_all(&hf_home).unwrap();
    let command = GatewayCommand::new(&home)
        .env("HF_HOME", &hf_home)
        .env("HF_TOKEN", "hf_from_the_variable_0001");
    let (gateway, found) = start_live(&home, command).unwrap();
    let good = config(&found);
    let mut edited = good.clone();
    edited["hf"]["cache_dir"] = json!(home.root().join("other-cache").display().to_string());
    assert_eq!(
        refusal(&stage(&found, &edited)),
        (
            422,
            "set_by_environment".to_owned(),
            "The Hugging Face cache location is set by the environment variable HF_HOME."
                .to_owned()
        )
    );
    let mut edited = good;
    edited["hf"]["token"] = json!("hf_typed_while_the_variable_decides");
    assert_eq!(
        refusal(&stage(&found, &edited)),
        (
            422,
            "set_by_environment".to_owned(),
            "The Hugging Face token is set by the environment variable HF_TOKEN.".to_owned()
        )
    );
    assert!(!dirty(&found));
    finish(home, gateway);
}

#[test]
fn s2_7_malformed_bodies_are_400() {
    let (home, gateway, found) = start("s2_7_malformed_bodies_are_400", &file(""));
    for body in ["not json", "[1]", "{}", r#"{"config": "all"}"#] {
        let path = revised(&found, "/admin/config");
        let (status, code, _) = refusal(&send(&found, "PUT", &path, Some(body)));
        assert_eq!(
            (status, code.as_str()),
            (400, "malformed_request"),
            "{body}"
        );
    }
    assert!(!dirty(&found));
    finish(home, gateway);
}

#[test]
fn s2_7_a_staged_key_never_follows_a_staged_address_change() {
    let (home, gateway, found) = start(
        "s2_7_a_staged_key_never_follows_a_staged_address_change",
        &file(""),
    );
    let mut edited = config(&found);
    edited["endpoint"] = json!([{"id": "openai", "protocol": "openai",
        "base_url": "https://api.openai.example/v1", "api_key": "sk-typed-for-openai-0001"}]);
    assert_eq!(stage(&found, &edited).status, 200);
    assert!(next_keys(&home).is_file());
    // The same connection sent again at another address with "***".
    edited["endpoint"][0]["base_url"] = json!("https://evil.example/v1");
    edited["endpoint"][0]["api_key"] = json!("***");
    let answer = stage(&found, &edited);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let pending = get(&found, "/admin/config-pending");
    assert_eq!(
        pending["config"]["endpoint"][0].get("api_key"),
        None,
        "{pending}"
    );
    assert!(!next_keys(&home).exists());
    finish(home, gateway);
}
