//! Part 22a: other apps' folders are checked by the test safeguard at start
//! (R-41.3), and a folder setting inside another app's private folder
//! (S-2.19, REQUIREMENTS R-55) makes the settings invalid (S-2.16). Part
//! 22i: the folders cache variables name are checked too (S-19.33).

use std::fs;

use gateway_conformance::discovery::{discovery_path, log_path, settings_path};
use gateway_conformance::{GatewayCommand, HarnessError, NO_HF, TestHome};

use super::tests::{EXIT_TIMEOUT, REFUSAL_DEADLINE, expect_refusal, outside};

/// Whether the harness itself refuses to start a Gateway given `name` =
/// `value` (its own check of the places, before any Gateway runs).
fn harness_refuses(home: &TestHome, name: &str, value: &std::path::Path) -> bool {
    let error = GatewayCommand::new(home)
        .env(name, value)
        .run(REFUSAL_DEADLINE)
        .unwrap_err();
    matches!(error, HarnessError::Outside { .. })
}

#[test]
fn r41_a_gateway_whose_ollama_models_is_outside_temp_is_refused() {
    let home =
        TestHome::new("r41_a_gateway_whose_ollama_models_is_outside_temp_is_refused").unwrap();
    let ollama = outside("ollama-models");
    let stderr = expect_refusal(
        &home,
        GatewayCommand::new(&home).env("OLLAMA_MODELS", &ollama),
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.contains(&ollama.display().to_string()), "{stderr}");
    assert!(harness_refuses(&home, "OLLAMA_MODELS", &ollama));
    home.remove().unwrap();
}

#[test]
fn r41_hermes_home_outside_temp_is_refused() {
    let home = TestHome::new("r41_hermes_home_outside_temp_is_refused").unwrap();
    // `HERMES_HOME` itself is the root (S-19.13).
    let hermes = outside("hermes");
    let stderr = expect_refusal(
        &home,
        GatewayCommand::new(&home).env("HERMES_HOME", &hermes),
    );
    for line in stderr.lines() {
        assert!(line.contains(&hermes.display().to_string()), "{line}");
    }
    assert!(harness_refuses(&home, "HERMES_HOME", &hermes));
    // `.../profiles/<name>`: the folder holding `profiles` is the root.
    let data = outside("hermes-data");
    let profile = data.join("profiles").join("work");
    let stderr = expect_refusal(
        &home,
        GatewayCommand::new(&home).env("HERMES_HOME", &profile),
    );
    assert!(stderr.contains(&data.display().to_string()), "{stderr}");
    assert!(harness_refuses(&home, "HERMES_HOME", &profile));
    home.remove().unwrap();
}

#[test]
fn s2_19_model_storage_dir_in_a_private_folder_stops_start_up() {
    let home = TestHome::new("s2_19_model_storage_dir_in_a_private_folder_stops_start_up").unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    // Named inside the test's own home, and never made (PLAN-22.md
    // question 3).
    let models = home.home().join(".unsloth").join("models");
    let written = models.display().to_string().replace('\\', "/");
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\napi_key = \"pf-key\"\n\n[local]\nmodel_storage_dir = \"{written}\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n"
        ),
    )
    .unwrap();
    let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
    assert!(!finished.status.success());
    let log = fs::read_to_string(log_path(&home)).unwrap();
    assert!(
        log.contains(&format!(
            "local.model_storage_dir ({written}) is inside another app's private folder, which the Gateway never reads or writes."
        )),
        "{log}"
    );
    assert!(!discovery_path(&home).exists());
    // Nothing was made there: the home's own listing holds no such folder.
    let made = fs::read_dir(home.home())
        .unwrap()
        .any(|entry| entry.unwrap().file_name().eq_ignore_ascii_case(".unsloth"));
    assert!(!made);
    home.remove().unwrap();
}

#[test]
fn r41_3_a_scan_folder_outside_temp_is_refused() {
    let home = TestHome::new("r41_3_a_scan_folder_outside_temp_is_refused").unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    // Named as text only: never made or looked at.
    let scan = outside("scan");
    let written = scan.display().to_string().replace('\\', "/");
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\napi_key = \"pf-key\"\n\n[local]\nscan_dirs = [\"{written}\"]\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n"
        ),
    )
    .unwrap();
    let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
    assert!(!finished.status.success());
    let log = fs::read_to_string(log_path(&home)).unwrap();
    let refusal = log
        .lines()
        .find(|line| line.contains("test safeguard: the scan folder"))
        .unwrap_or_else(|| panic!("{log}"));
    assert!(refusal.contains(&scan.display().to_string()), "{refusal}");
    assert!(!discovery_path(&home).exists());
    home.remove().unwrap();
}

#[test]
fn r41_3_s19_33_a_cache_variable_outside_temp_is_refused() {
    let home = TestHome::new("r41_3_s19_33_a_cache_variable_outside_temp_is_refused").unwrap();
    // Named as text only: never made or looked at.
    for (name, folder) in [
        ("UV_CACHE_DIR", outside("uv-cache")),
        ("XDG_CACHE_HOME", outside("xdg-cache")),
    ] {
        let stderr = expect_refusal(&home, GatewayCommand::new(&home).env(name, &folder));
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        assert!(stderr.contains(&folder.display().to_string()), "{stderr}");
        assert!(harness_refuses(&home, name, &folder), "{name}");
    }
    home.remove().unwrap();
}
