//! Switching profiles while models run (S-10.26, C-7.3), from outside: the
//! switch is saved and loads or unloads nothing at once; the next start
//! loads only the chosen profile's models (S-1.2).

use std::fmt::Write as _;
use std::fs;
use std::time::Duration;

use gateway_conformance::discovery::settings_path;
use gateway_conformance::http::{post, post_shutdown};
use gateway_conformance::state_file_beside;
use gateway_fakes::llama::Control;
use serde_json::{Value, json};

use super::tests::{
    NAME, finish, get, launch, model_file, runs, setup, toml_path, wait_for_list, wait_for_log,
};

/// For a Gateway expected to stop by itself.
const EXIT_TIMEOUT: Duration = Duration::from_secs(30);

#[test]
fn s10_26_s1_2_c7_3_a_switch_loads_and_unloads_nothing_until_the_next_start() {
    let setup = setup(
        "s10_26_a_switch_loads_and_unloads_nothing",
        &Control::default(),
        &[(NAME, "")],
        "[[profile]]\nname = \"empty\"\nmodels = []\n",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let answer = post(
        found.port,
        "/admin/switch-profile",
        &[&found.bearer()],
        &json!({"name": "empty"}).to_string(),
    )
    .unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap(),
        json!({"profile": "empty", "restart_required": true})
    );
    // The running model stays, and the running profile is unchanged.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(get(&found, "/v1/models")["data"][0]["id"], json!(NAME));
    assert_eq!(get(&found, "/admin/status")["profile"], json!("default"));
    assert_eq!(runs(&setup).len(), 1);
    let saved = state_file_beside(&settings_path(&setup.home));
    assert_eq!(
        fs::read_to_string(&saved).unwrap(),
        "active_profile = \"empty\"\n"
    );
    // The next start loads only the chosen profile's models: none.
    assert_eq!(
        post_shutdown(found.port, Some(&found.api_key))
            .unwrap()
            .status,
        202
    );
    assert!(gateway.wait(EXIT_TIMEOUT).unwrap().status.success());
    let (gateway, found) = launch(&setup);
    wait_for_log(&setup.home, "profile \"empty\"");
    assert_eq!(get(&found, "/admin/status")["profile"], json!("empty"));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(get(&found, "/v1/models")["data"], json!([]));
    assert_eq!(runs(&setup).len(), 1);
    finish(setup, gateway);
}

/// `POST path` with the key and `{"model": model}`: the status and body.
fn model_call(
    found: &gateway_conformance::discovery::Discovery,
    path: &str,
    model: &str,
) -> (u16, Value) {
    let answer = post(
        found.port,
        path,
        &[&found.bearer()],
        &json!({"model": model}).to_string(),
    )
    .unwrap();
    (answer.status, answer.json().unwrap())
}

#[test]
fn s10_26_c12_2_loads_and_unloads_change_neither_the_profile_nor_the_saved_files() {
    let setup = setup(
        "s10_26_loads_change_no_profile",
        &Control::default(),
        &[(NAME, "")],
        "",
    );
    // A model the profile does not name.
    let other = model_file(&setup.home, "other");
    fs::write(&other, b"GGUF for the fake").unwrap();
    let settings = settings_path(&setup.home);
    let mut contents = fs::read_to_string(&settings).unwrap();
    write!(
        contents,
        "\n[[local_model]]\nname = \"other\"\nsource = \"{}\"\n",
        toml_path(&other)
    )
    .unwrap();
    fs::write(&settings, &contents).unwrap();
    let saved = state_file_beside(&settings);
    let selection = fs::read_to_string(&saved).unwrap();
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    // Unloading the profile's model, loading one it does not name, then
    // loading the profile's model again.
    for (path, model) in [
        ("/admin/unload-model", NAME),
        ("/admin/load-model", "other"),
        ("/admin/load-model", NAME),
    ] {
        let (status, body) = model_call(&found, path, model);
        assert_eq!(status, 200, "{path} {model}: {body}");
    }
    assert_eq!(get(&found, "/admin/status")["profile"], json!("default"));
    assert_eq!(
        get(&found, "/admin/profiles"),
        json!({"profiles": ["default"]})
    );
    assert_eq!(fs::read_to_string(&saved).unwrap(), selection);
    assert_eq!(fs::read_to_string(&settings).unwrap(), contents);
    finish(setup, gateway);
}
