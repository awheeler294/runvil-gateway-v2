//! Part 26e: applying a staged edit with `POST /admin/config-apply`
//! (S-2.9). Seen from outside: the answers, the files in the temporary
//! home and the log. An apply cut short by a stop is made by placing the
//! files it would leave before a start; no process is stopped half way.
//! What the changes then do while the Gateway runs is part 26f's
//! (`tests/models/applied.rs`).

use std::fs;
use std::path::{Path, PathBuf};

use gateway_conformance::discovery::{log_path, settings_path, start_live};
use gateway_conformance::{GatewayCommand, NO_HF, TestHome};
use serde_json::{Value, json};

use super::staging::{
    bare, config, dirty, file, files, finish, get, holds, next, next_keys, refusal, revised, send,
    stage, start,
};

/// `POST /admin/config-apply`, as status and JSON.
fn apply(found: &gateway_conformance::discovery::Discovery) -> (u16, Value) {
    let answer = send(found, "POST", &revised(found, "/admin/config-apply"), None);
    let body = answer.json().unwrap_or(Value::Null);
    let body = if answer.status == 200 {
        bare(body)
    } else {
        body
    };
    (answer.status, body)
}

/// `gateway.secrets.toml` beside the settings file of `home`.
fn store(home: &TestHome) -> PathBuf {
    settings_path(home).with_file_name("gateway.secrets.toml")
}

/// `gateway.secrets.toml.previous` beside the settings file of `home`.
fn previous(home: &TestHome) -> PathBuf {
    settings_path(home).with_file_name("gateway.secrets.toml.previous")
}

fn log(home: &TestHome) -> String {
    fs::read_to_string(log_path(home)).unwrap_or_default()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

/// Changes taken without a restart (the next load, the next request).
const APPLIED: &str = r#"{"applied": true, "reloaded": true, "restart_required": false}"#;

#[test]
fn s2_9_e1_22_apply_keeps_comments_and_layout() {
    let text = file("");
    let (home, gateway, found) = start("s2_9_e1_22_apply_keeps_comments_and_layout", &text);
    let mut edited = config(&found);
    edited["local"]["max_loaded_models"] = json!(2);
    edited["downloads"] = json!({"on_request": true});
    assert_eq!(stage(&found, &edited).status, 200);
    let staged = read(&next(&home));
    let (status, answer) = apply(&found);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer, serde_json::from_str::<Value>(APPLIED).unwrap());
    // The staged file, byte for byte: comments, order and layout kept, the
    // new section in S-2.1's place (after `[local]`, before `[hf]`).
    let written = read(&settings_path(&home));
    assert_eq!(written, staged);
    assert!(written.starts_with("# The owner's comment.\n"), "{written}");
    assert!(
        written.contains("max_loaded_models = 2 # one at a time\n"),
        "{written}"
    );
    let (local, downloads, hf) = (
        written.find("[local]").unwrap(),
        written.find("[downloads]").unwrap(),
        written.find("[hf]").unwrap(),
    );
    assert!(local < downloads && downloads < hf, "{written}");
    assert!(!next(&home).exists() && !next_keys(&home).exists());
    assert!(!dirty(&found));
    assert_eq!(config(&found)["local"]["max_loaded_models"], 2);
    // Done, the progress summary is idle again (C-7.4).
    assert_eq!(
        get(&found, "/admin/status")["progress"],
        json!({"busy": false, "text": ""})
    );
    gateway.kill().unwrap();
    assert!(log(&home).contains("applied the staged settings edit"));
    // At the next start the applied value is in effect.
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let read = get(&found, "/admin/config");
    assert_eq!(read["settings"]["local.max_loaded_models"]["value"], 2);
    finish(home, gateway);
}

#[test]
fn s2_9_nothing_staged_answers_applied_false() {
    let text = file("");
    let (home, gateway, found) = start("s2_9_nothing_staged_answers_applied_false", &text);
    assert_eq!(
        apply(&found),
        (
            200,
            json!({"applied": false, "reloaded": false, "restart_required": false})
        )
    );
    assert_eq!(read(&settings_path(&home)), text);
    finish(home, gateway);
}

#[test]
fn s2_32_s2_5_old_format_keys_survive_an_apply() {
    let home = TestHome::new("s2_32_s2_5_old_format_keys_survive_an_apply").unwrap();
    let path = settings_path(&home);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let old = format!(
        "{}\n[hf]\nbase_url = \"{NO_HF}\"\n",
        include_str!("../old_settings/old-format.toml")
    );
    fs::write(&path, &old).unwrap();
    fs::write(path.with_file_name(".env"), "FROM_ENV=old-key\n").unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let mut edited = config(&found);
    edited["stt"]["window_seconds"] = json!(20);
    let staged = stage(&found, &edited);
    assert_eq!(staged.status, 200, "{}", staged.text());
    let (status, answer) = apply(&found);
    assert_eq!(status, 200, "{answer}");
    // Every key with no effect, every reference and every line is kept;
    // only the value changed.
    assert_eq!(
        read(&path),
        old.replace("window_seconds = 15", "window_seconds = 20")
    );
    gateway.kill().unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    assert_eq!(found.api_key, "old-key");
    assert_eq!(config(&found)["stt"]["window_seconds"], 20);
    finish(home, gateway);
}

#[test]
fn s2_9_e1_3_a_settings_file_edited_by_hand_since_staging_is_refused() {
    let (home, gateway, found) = start(
        "s2_9_a_settings_file_edited_by_hand_since_staging_is_refused",
        &file(""),
    );
    let mut edited = config(&found);
    edited["local"]["max_loaded_models"] = json!(2);
    assert_eq!(stage(&found, &edited).status, 200);
    // A hand edit since staging is the owner's own: the apply never undoes it.
    let hand = file("").replace("bind = \"127.0.0.1:0\"", "bind = \"127.0.0.1:1\"");
    fs::write(settings_path(&home), &hand).unwrap();
    let (status, code, message) = refusal(&send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    ));
    assert_eq!((status, code.as_str()), (409, "config_file_changed"));
    assert!(message.contains("changed by hand after"), "{message}");
    assert_eq!(read(&settings_path(&home)), hand);
    assert!(dirty(&found));
    // Reverted and staged again from the file as it is now, it applies.
    assert_eq!(
        send(&found, "POST", "/admin/config-revert", None).status,
        200
    );
    let mut edited = config(&found);
    edited["local"]["max_loaded_models"] = json!(2);
    assert_eq!(stage(&found, &edited).status, 200);
    assert_eq!(apply(&found).0, 200);
    assert_eq!(
        read(&settings_path(&home)),
        hand.replace("max_loaded_models = 1 #", "max_loaded_models = 2 #")
    );
    finish(home, gateway);
}

#[test]
fn s2_9_an_edit_that_no_longer_passes_is_422_and_stays_staged() {
    let (home, gateway, found) = start(
        "s2_9_an_edit_that_no_longer_passes_is_422_and_stays_staged",
        &file(""),
    );
    // A cache folder whose parent is removed after staging (S-2.17). (A
    // staged write may not add a `${NAME}` reference, and `.env` is read
    // into the Gateway's environment at start, so a reference can't be
    // made to fail later: OVERNIGHT-DECISIONS.md 398, 406.)
    let parent = home.root().join("apply-cache-parent");
    fs::create_dir_all(&parent).unwrap();
    let mut edited = config(&found);
    edited["hf"]["cache_dir"] = json!(parent.join("hub").display().to_string());
    let staged = stage(&found, &edited);
    assert_eq!(staged.status, 200, "{}", staged.text());
    fs::remove_dir(&parent).unwrap();
    let (status, code, message) = refusal(&send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    ));
    assert_eq!((status, code.as_str()), (422, "config_write_rejected"));
    assert!(
        message.contains("The parent folder does not exist."),
        "{message}"
    );
    assert_eq!(read(&settings_path(&home)), file(""));
    assert!(dirty(&found));
    finish(home, gateway);
}

/// A Gateway for `test` with an edit staged that sets `max_loaded_models`
/// to 2 and types a Hugging Face token, then stopped: the home, the
/// staged file, the staged store's entries (without its `paired` line) and
/// the token.
fn staged_then_stopped(test: &str) -> (TestHome, String, String, &'static str) {
    const TOKEN: &str = "hf_interrupted_marker_token_0001";
    let (home, gateway, found) = start(test, &file(""));
    let mut edited = config(&found);
    edited["local"]["max_loaded_models"] = json!(2);
    edited["hf"]["token"] = json!(TOKEN);
    assert_eq!(stage(&found, &edited).status, 200);
    gateway.kill().unwrap();
    let staged = read(&next(&home));
    let staged_keys = read(&next_keys(&home));
    let entries = staged_keys.split_once('\n').unwrap().1.to_owned();
    (home, staged, entries, TOKEN)
}

#[test]
fn s2_9_an_interrupted_apply_is_finished_at_start() {
    let (home, staged, entries, token) =
        staged_then_stopped("s2_9_an_interrupted_apply_is_finished_at_start");
    // As a stop between steps b and c leaves it.
    fs::write(previous(&home), "").unwrap();
    fs::write(store(&home), entries).unwrap();
    fs::write(settings_path(&home), &staged).unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    assert!(!next(&home).exists() && !next_keys(&home).exists());
    assert!(!previous(&home).exists());
    assert!(!dirty(&found));
    let read = get(&found, "/admin/config");
    assert_eq!(read["settings"]["local.max_loaded_models"]["value"], 2);
    assert_eq!(read["settings"]["hf.token"]["status"], "set");
    assert_eq!(read["config"]["hf"]["token"], "***");
    gateway.kill().unwrap();
    let log = log(&home);
    assert!(
        log.contains("finished an apply that was interrupted"),
        "{log}"
    );
    assert!(!log.contains(token), "{log}");
    home.remove().unwrap();
}

#[test]
fn s2_9_an_interrupted_apply_is_undone_at_start() {
    let (home, staged, entries, _) =
        staged_then_stopped("s2_9_an_interrupted_apply_is_undone_at_start");
    let text = read(&settings_path(&home));
    // As a stop between steps a and b leaves it: no store before.
    fs::write(previous(&home), "").unwrap();
    fs::write(store(&home), entries).unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    assert_eq!(read(&store(&home)), "");
    assert!(!previous(&home).exists());
    assert_eq!(read(&settings_path(&home)), text);
    assert_eq!(read(&next(&home)), staged);
    assert!(dirty(&found));
    let settings = get(&found, "/admin/config")["settings"].clone();
    assert_eq!(settings["local.max_loaded_models"]["value"], 1);
    assert_eq!(settings["hf.token"]["status"], "missing");
    // The edit can still be applied.
    assert_eq!(apply(&found).0, 200);
    assert_eq!(read(&settings_path(&home)), staged);
    gateway.kill().unwrap();
    let log = log(&home);
    assert!(
        log.contains("undid an apply that was interrupted; the edit is still staged"),
        "{log}"
    );
    home.remove().unwrap();
}

#[test]
fn s2_13_after_apply_the_key_is_saved_not_in_gateway_toml() {
    const MARKER: &str = "sk-apply-marker-0f9e8d7c6b5a4";
    let more = "\n[[endpoint]]\nid = \"openai\"\nprotocol = \"openai\"\nbase_url = \"https://api.openai.example/v1\"\n";
    let (home, gateway, found) = start(
        "s2_13_after_apply_the_key_is_saved_not_in_gateway_toml",
        &file(more),
    );
    let mut edited = config(&found);
    edited["endpoint"][0]["api_key"] = json!(MARKER);
    let mut answers = vec![stage(&found, &edited).text()];
    let (status, answer) = apply(&found);
    assert_eq!(status, 200, "{answer}");
    answers.push(answer.to_string());
    // The file has no key; the store has it; `config` shows "***".
    assert_eq!(read(&settings_path(&home)), file(more));
    assert!(store(&home).is_file());
    let shown = get(&found, "/admin/config");
    assert_eq!(shown["config"]["endpoint"][0]["api_key"], "***");
    answers.push(shown.to_string());
    // Read and sent back, the key is kept.
    assert_eq!(stage(&found, &shown["config"]).status, 200);
    gateway.kill().unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let settings = get(&found, "/admin/config")["settings"].clone();
    assert_eq!(settings["endpoint.openai.api_key"]["status"], "set");
    answers.push(settings.to_string());
    gateway.kill().unwrap();
    for answer in &answers {
        assert!(!answer.contains(MARKER), "{answer}");
    }
    for (path, bytes) in files(home.root()) {
        assert!(!holds(&bytes, MARKER), "the key is in {}", path.display());
    }
    assert!(!log(&home).contains(MARKER));
    home.remove().unwrap();
}

#[test]
fn s2_13_c11_2_a_damaged_key_file_or_unreadable_store_is_500_config_write_error() {
    let (home, gateway, found) = start(
        "s2_13_c11_2_a_damaged_key_file_or_unreadable_store_is_500",
        &file(""),
    );
    let mut edited = config(&found);
    edited["hf"]["token"] = json!("hf_never_saved_token_0001");
    assert_eq!(stage(&found, &edited).status, 200);
    let key_file = settings_path(&home).with_file_name("secret.key");
    let key = fs::read(&key_file).unwrap();
    fs::write(&key_file, "damaged").unwrap();
    let (status, code, message) = refusal(&send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    ));
    assert_eq!((status, code.as_str()), (500, "config_write_error"));
    assert!(
        message.ends_with("is damaged (it should hold 64 hex characters)"),
        "{message}"
    );
    fs::write(&key_file, key).unwrap();
    fs::write(store(&home), "not = [toml").unwrap();
    let (status, code, message) = refusal(&send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    ));
    assert_eq!((status, code.as_str()), (500, "config_write_error"));
    assert!(message.contains("it is kept as it is"), "{message}");
    assert_eq!(read(&store(&home)), "not = [toml");
    assert_eq!(read(&settings_path(&home)), file(""));
    assert!(dirty(&found));
    finish(home, gateway);
}

#[test]
fn s2_9_a_speech_change_answers_restart_required_and_loads_nothing() {
    let text = file("\n[[profile]]\nname = \"p\"\nmodels = []\n");
    let home = super::staging::home_with("s2_9_a_speech_change_restart", &text);
    gateway_conformance::select_profile(&settings_path(&home), "p").unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let mut edited = config(&found);
    edited["stt"] = json!({"window_seconds": 9});
    edited["stt_model"] = json!([
        {"name": "ears", "role": "interim", "source": "https://h.example/ears.bin",
         "sha256": "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002"}
    ]);
    edited["profile"] = json!([{"name": "p", "models": ["ears"]}]);
    assert_eq!(stage(&found, &edited).status, 200);
    let (status, answer) = apply(&found);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["applied"], true, "{answer}");
    assert_eq!(answer["restart_required"], true, "{answer}");
    // Speech loads once per start, from the profile chosen then (S-23.5).
    assert_eq!(
        get(&found, "/admin/status")["speech"],
        json!({"configured": false, "ready": false, "gpu": false})
    );
    finish(home, gateway);
}
