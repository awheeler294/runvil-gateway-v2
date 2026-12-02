//! `GET /admin/status` in full (S-10.24) and each local model's entry in it
//! (S-10.25), with `?model=` (S-10.24, S-3.11), the `[local]` loading keys
//! it shows (S-2.23, S-10.11, S-10.12) and the picker's state with and
//! without a start-up profile (S-1.2, S-9.1, C-5.1), from outside.

use std::fmt::Write as _;
use std::fs;
use std::time::Duration;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::http::{post_shutdown, request};
use gateway_conformance::state_file_beside;
use gateway_fakes::llama::Control;
use serde_json::{Value, json};

use super::tests::{
    NAME, Setup, finish, get, launch, model_file, runs, setup, toml_path, wait_for_list, wait_until,
};

/// The model the profile does not load.
const OTHER: &str = "other";

/// A home whose profile loads [`NAME`], with [`OTHER`] configured beside
/// it, never loaded, and `extra` in the settings.
fn with_other(which: &str, extra: &str) -> Setup {
    let setup = setup(which, &Control::default(), &[(NAME, "")], extra);
    let other = model_file(&setup.home, OTHER);
    fs::write(&other, b"GGUF for the fake").unwrap();
    let settings = settings_path(&setup.home);
    let mut text = fs::read_to_string(&settings).unwrap();
    write!(
        text,
        "\n[[local_model]]\nname = \"{OTHER}\"\nsource = \"{}\"\n",
        toml_path(&other)
    )
    .unwrap();
    fs::write(&settings, text).unwrap();
    setup
}

/// `GET path` with the key: the status and the JSON body.
fn ask(found: &Discovery, path: &str) -> (u16, Value) {
    let answer = request(found.port, "GET", path, &[&found.bearer()]).unwrap();
    (answer.status, answer.json().unwrap())
}

/// The sign-in cookie `/auth` sets, as a `Cookie` header.
fn cookie(found: &Discovery) -> String {
    let path = format!("/auth?key={}", found.api_key);
    let answer = request(found.port, "GET", &path, &[]).unwrap();
    assert_eq!(answer.status, 302);
    let set = answer.header("set-cookie").unwrap();
    format!("Cookie: {}", set.split(';').next().unwrap())
}

/// `row` without its `idle_seconds`, which moves with the clock.
fn without_idle(row: &Value) -> Value {
    let mut row = row.clone();
    row.as_object_mut().unwrap().remove("idle_seconds");
    row
}

#[test]
fn s10_24_s10_25_status_answers_every_field_and_each_local_models_entry() {
    let setup = with_other("s10_24_status_answers_every_field", "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (code, status) = ask(&found, "/admin/status");
    assert_eq!(code, 200, "{status}");
    // The fields beside the contract's (S-10.24).
    assert!(
        status["config_generation"]
            .as_str()
            .is_some_and(|text| !text.is_empty()),
        "{status}"
    );
    assert_eq!(status["supervised"], json!(false));
    assert_eq!(status["model_allowlist"], json!([NAME]));
    assert_eq!(status["local_children"], json!(1));
    assert_eq!(status["vram_gb"].as_f64(), Some(0.0));
    assert_eq!(status["queue"], json!({"active": null, "pending": []}));
    assert_eq!(status["loaded"], json!([NAME]));
    assert_eq!(status["max_loaded_models"], json!(1));
    assert_eq!(status["co_residency"], json!("off"));
    // Those that were there before.
    assert_eq!(status["profile"], json!("default"));
    assert_eq!(status["models"], json!([NAME]));
    assert_eq!(status["loading_models"], json!([]));
    assert_eq!(status["progress"], json!({"busy": false, "text": ""}));
    assert_eq!(status["endpoints"].as_array().unwrap().len(), 4);
    assert!(status["speech"]["configured"].is_boolean(), "{status}");
    assert_eq!(status["version"], json!(env!("CARGO_PKG_VERSION")));
    // The entries: the file's order, the loaded one first (S-10.25).
    let rows = status["local_models"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{status}");
    let ready = &rows[0];
    assert_eq!(ready["name"], json!(NAME));
    assert_eq!(ready["state"], json!("ready"));
    assert_eq!(ready["error"], Value::Null);
    assert_eq!(ready["loaded"], json!(true));
    assert!(ready["pid"].as_u64().is_some_and(|pid| pid > 0), "{ready}");
    assert_eq!(ready["in_progress"], json!(0));
    assert!(ready["idle_seconds"].is_u64(), "{ready}");
    assert_eq!(ready["restarts"], json!(0));
    let total = ready["bytes_total"].as_u64().unwrap();
    assert!(total > 0, "{ready}");
    assert_eq!(ready["bytes_loaded"], json!(total));
    assert_eq!(ready["slots"], json!(1));
    assert_eq!(ready["running"], json!(0));
    assert_eq!(ready["waiting"], json!(0));
    assert_eq!(ready["reload_required"], json!(false));
    assert_eq!(ready["recommended_sampling"], Value::Null);
    assert_eq!(
        ready["context"],
        get(&found, "/v1/models")["data"][0]["context"]
    );
    assert_eq!(ready["max_context"], Value::Null);
    // The configured model never loaded: everything not running is null.
    let idle = &rows[1];
    assert_eq!(idle["name"], json!(OTHER));
    assert_eq!(idle["state"], json!("unloaded"));
    assert_eq!(idle["error"], Value::Null);
    assert_eq!(idle["loaded"], json!(false));
    assert_eq!(idle["pid"], Value::Null);
    assert_eq!(idle["in_progress"], json!(0));
    assert!(idle["idle_seconds"].is_u64(), "{idle}");
    assert_eq!(idle["restarts"], json!(0));
    assert_eq!(idle["bytes_loaded"], json!(0));
    assert_eq!(idle["bytes_total"], json!(0));
    for key in ["slots", "running", "waiting", "context", "max_context"] {
        assert_eq!(idle[key], Value::Null, "{key}: {idle}");
    }
    assert_eq!(idle["reload_required"], json!(false));
    finish(setup, gateway);
}

#[test]
fn s2_23_s10_24_status_shows_the_loading_keys_in_effect() {
    let setup = with_other(
        "s2_23_status_shows_the_loading_keys",
        "[local]\nmax_loaded_models = 3\nco_residency = \"fit\"\nidle_unload_seconds = 120\nload_on_request = true\n",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (_, status) = ask(&found, "/admin/status");
    assert_eq!(status["max_loaded_models"], json!(3), "{status}");
    assert_eq!(status["co_residency"], json!("fit"), "{status}");
    finish(setup, gateway);
}

#[test]
fn s10_24_s10_25_s3_11_a_model_asked_for_alone_gives_its_entry_or_the_refusal() {
    let extra = "[[endpoint]]\nid = \"far\"\nbase_url = \"http://127.0.0.1:9/v1/\"\napi_key = \"k\"\n\n\
                 [[model]]\nname = \"far/chat\"\nupstream = \"x\"\ncontext = 8192\nendpoints = [\"far\"]\n";
    let setup = with_other("s10_24_a_model_asked_for_alone", extra);
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME, "far/chat"]);
    let (_, status) = ask(&found, "/admin/status");
    // Its entry alone, whatever its state.
    for (name, position) in [(NAME, 0), (OTHER, 1)] {
        let (code, entry) = ask(&found, &format!("/admin/status?model={name}"));
        assert_eq!(code, 200, "{entry}");
        assert_eq!(
            without_idle(&entry),
            without_idle(&status["local_models"][position]),
            "{name}"
        );
    }
    // No such model; an online model.
    let (code, body) = ask(&found, "/admin/status?model=nothing");
    assert_eq!(code, 404, "{body}");
    assert_eq!(body["error"]["code"], json!("model_not_found"), "{body}");
    let (code, body) = ask(&found, "/admin/status?model=far/chat");
    assert_eq!(code, 400, "{body}");
    assert_eq!(body["error"]["code"], json!("model_not_local"), "{body}");
    assert_eq!(
        body["error"]["message"],
        json!("`far/chat` is an online model; there is nothing to load or unload")
    );
    // A keyless request: 401 (S-3.2), whatever the query.
    let keyless = request(found.port, "GET", "/admin/status?model=other", &[]).unwrap();
    assert_eq!(keyless.status, 401);
    finish(setup, gateway);
}

#[test]
fn s10_24_s3_9_s3_11_a_location_is_shown_to_the_key_as_a_code_and_taken_back() {
    let setup = setup(
        "s10_24_a_location_is_shown_as_a_code",
        &Control::default(),
        &[(NAME, "")],
        "",
    );
    let models = setup.home.home().join(".runvil").join("models");
    fs::create_dir_all(&models).unwrap();
    let hand = models.join("Hand-Q4_K_M.gguf");
    fs::write(&hand, b"GGUF for the fake").unwrap();
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    // Loading it by its public name puts it among the entries.
    let loaded = gateway_conformance::http::post(
        found.port,
        "/admin/load-model",
        &[&found.bearer()],
        &json!({"model": "Hand-Q4_K_M"}).to_string(),
    )
    .unwrap();
    assert_eq!(loaded.status, 200, "{}", loaded.text());
    let (_, status) = ask(&found, "/admin/status");
    let rows = status["local_models"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{status}");
    let code = rows[1]["name"].as_str().unwrap().to_owned();
    assert!(code.starts_with("loc:"), "{status}");
    assert!(!status.to_string().contains(".runvil"), "{status}");
    let (answered, entry) = ask(&found, &format!("/admin/status?model={code}"));
    assert_eq!(answered, 200, "{entry}");
    assert_eq!(entry["name"], json!(code));
    // The page's cookie sees the path.
    let cookie = cookie(&found);
    let seen = request(
        found.port,
        "GET",
        "/admin/status",
        &[&cookie, "Sec-Fetch-Site: same-origin"],
    )
    .unwrap()
    .json()
    .unwrap();
    assert_eq!(
        seen["local_models"][1]["name"],
        json!(hand.display().to_string())
    );
    // It took the place of the first (the limit is 1, S-10.11); `loaded`
    // names it as the entry does.
    assert_eq!(rows[0]["state"], json!("unloaded"));
    assert_eq!(status["loaded"], json!([code]));
    finish(setup, gateway);
}

#[test]
fn s1_2_s10_24_s9_1_with_no_profile_nothing_loads_and_the_picker_is_empty() {
    let setup = with_other("s1_2_with_no_profile_nothing_loads", "");
    // The saved selection is gone: no profile is chosen at start.
    fs::remove_file(state_file_beside(&settings_path(&setup.home))).unwrap();
    let (gateway, found) = launch(&setup);
    std::thread::sleep(Duration::from_millis(500));
    let (_, status) = ask(&found, "/admin/status");
    assert_eq!(status["profile"], Value::Null, "{status}");
    assert_eq!(status["model_allowlist"], Value::Null, "{status}");
    assert_eq!(status["models"], json!([]));
    assert_eq!(status["loaded"], json!([]));
    assert_eq!(status["local_children"], json!(0));
    let rows = status["local_models"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{status}");
    for row in rows {
        assert_eq!(row["state"], json!("unloaded"), "{row}");
        assert_eq!(row["loaded"], json!(false));
    }
    assert_eq!(rows[0]["name"], json!(NAME));
    assert_eq!(get(&found, "/v1/models")["data"], json!([]));
    assert!(runs(&setup).is_empty());
    finish(setup, gateway);
}

#[test]
fn s10_24_the_config_generation_changes_at_every_start() {
    let setup = with_other("s10_24_the_config_generation_changes", "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let first = get(&found, "/admin/status")["config_generation"].clone();
    assert_eq!(
        post_shutdown(found.port, Some(&found.api_key))
            .unwrap()
            .status,
        202
    );
    assert!(
        gateway
            .wait(Duration::from_secs(30))
            .unwrap()
            .status
            .success()
    );
    let (gateway, found) = launch(&setup);
    let second = get(&found, "/admin/status")["config_generation"].clone();
    assert!(first.is_string() && second.is_string());
    assert_ne!(first, second);
    finish(setup, gateway);
}

#[test]
fn s10_24_s3_9_the_allowlist_shows_a_location_as_its_code_to_the_key() {
    let setup = setup(
        "s10_24_the_allowlist_hides_a_location",
        &Control::default(),
        &[(NAME, "")],
        "",
    );
    let file = model_file(&setup.home, "by-path");
    fs::write(&file, b"GGUF for the fake").unwrap();
    let path = toml_path(&file);
    let settings = settings_path(&setup.home);
    let text = fs::read_to_string(&settings).unwrap();
    let text = text.replace(
        &format!("models = [\"{NAME}\"]"),
        &format!("models = [\"{NAME}\", \"{path}\"]"),
    );
    fs::write(
        &settings,
        format!("{text}\n[[local_model]]\nname = \"{path}\"\nsource = \"{path}\"\n"),
    )
    .unwrap();
    let (gateway, found) = launch(&setup);
    wait_until("both models ready", || {
        (ask(&found, "/admin/status").1["loaded"]
            .as_array()
            .unwrap()
            .len()
            == 2)
            .then_some(())
    });
    let (_, status) = ask(&found, "/admin/status");
    let list = status["model_allowlist"].as_array().unwrap();
    assert_eq!(list[0], json!(NAME), "{status}");
    assert!(list[1].as_str().unwrap().starts_with("loc:"), "{status}");
    assert!(!status.to_string().contains("by-path.gguf"), "{status}");
    finish(setup, gateway);
}

#[test]
fn s10_24_an_empty_model_is_a_name_nothing_has() {
    let setup = with_other("s10_24_an_empty_model_is_a_name", "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (code, body) = ask(&found, "/admin/status?model=");
    assert_eq!(code, 404, "{body}");
    assert_eq!(body["error"]["code"], json!("model_not_found"), "{body}");
    finish(setup, gateway);
}
