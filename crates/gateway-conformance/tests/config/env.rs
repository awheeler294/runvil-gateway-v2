//! Part 26b: `GET /admin/env` (S-2.3) lists the variables of `.env` and
//! of the settings file's `${NAME}` references by name, never their
//! values; `PUT /admin/env` is 405; a `.env` that can no longer be read is
//! 500 `env_file_error`.

use std::fs;

use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
use gateway_conformance::http::{RawResponse, request};
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome};
use serde_json::{Value, json};

/// The value `.env` gives the Hugging Face token.
const SECRET: &str = "hf_envsecretvalue_6789";
/// The value of a `.env` variable no setting uses.
const SHORT: &str = "tiny";

/// A Gateway whose `[hf] token` is `${RGW_HF_SECRET}`, given by `.env`
/// beside the settings file with one more variable.
fn start(test: &str) -> (TestHome, RunningGateway, Discovery) {
    let home = TestHome::new(test).unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"env-test-key\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\ntoken = \"${{RGW_HF_SECRET}}\"\n"
        ),
    )
    .unwrap();
    fs::write(
        settings.with_file_name(".env"),
        format!("RGW_HF_SECRET={SECRET}\nRGW_UNUSED={SHORT}\n"),
    )
    .unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    (home, gateway, found)
}

fn ask(found: &Discovery, method: &str) -> RawResponse {
    request(found.port, method, "/admin/env", &[&found.bearer()]).unwrap()
}

#[test]
fn s2_3_admin_env_lists_names_never_values() {
    let (home, gateway, found) = start("s2_3_admin_env_lists_names");
    let answer = ask(&found, "GET");
    assert_eq!(answer.status, 200, "{}", answer.text());
    let text = answer.text();
    assert!(!text.contains(SECRET), "{text}");
    assert!(!text.contains(SHORT), "{text}");
    let body: Value = answer.json().unwrap();
    assert_eq!(
        body,
        json!({"variables": [
            {"name": "RGW_HF_SECRET", "set": true, "hint": "hf_\u{2026}6789", "used_by": ["hf.token"]},
            {"name": "RGW_UNUSED", "set": true, "hint": "\u{2022}\u{2022}\u{2022}\u{2022}", "used_by": []},
        ]})
    );
    gateway.kill().unwrap();
    let log = fs::read_to_string(log_path(&home)).unwrap_or_default();
    assert!(!log.contains(SECRET), "{log}");
}

#[test]
fn s2_3_put_admin_env_is_405() {
    let (home, gateway, found) = start("s2_3_put_admin_env_is_405");
    let before = fs::read(settings_path(&home).with_file_name(".env")).unwrap();
    let answer = ask(&found, "PUT");
    assert_eq!(answer.status, 405, "{}", answer.text());
    assert_eq!(answer.header("allow"), Some("GET"));
    assert!(
        !settings_path(&home).with_file_name(".env.next").exists(),
        "nothing is staged"
    );
    assert_eq!(
        fs::read(settings_path(&home).with_file_name(".env")).unwrap(),
        before
    );
    gateway.kill().unwrap();
}

#[test]
fn s2_3_an_unreadable_dot_env_is_env_file_error() {
    let (home, gateway, found) = start("s2_3_an_unreadable_dot_env");
    // Edited by hand after start into a line that cannot be read.
    fs::write(
        settings_path(&home).with_file_name(".env"),
        format!("RGW_HF_SECRET={SECRET}\nnot a line\n"),
    )
    .unwrap();
    let answer = ask(&found, "GET");
    assert_eq!(answer.status, 500, "{}", answer.text());
    let body: Value = answer.json().unwrap();
    assert_eq!(body["error"]["code"], "env_file_error");
    let text = answer.text();
    assert!(!text.contains(SECRET), "{text}");
    let root = home.root().display().to_string();
    assert!(!text.contains(&root), "{text}");
    assert!(!text.contains(&root.replace('\\', "\\\\")), "{text}");
    gateway.kill().unwrap();
}
