use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::{HOME_VARIABLE, NoHome, Placed, Places};

fn places(vars: &[(&str, &str)]) -> Result<Places, NoHome> {
    let map: HashMap<String, OsString> = vars
        .iter()
        .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
        .collect();
    Places::from_env(|name| map.get(name).cloned())
}

#[test]
fn c1_1_c12_1_c12_4_c12_5_s2_16_the_contracts_layout_under_the_home_folder() {
    let home = Path::new("H:").join("home");
    let found = places(&[(HOME_VARIABLE, home.to_str().unwrap())]).unwrap();
    let runvil = home.join(".runvil");
    assert_eq!(found.home, home);
    assert_eq!(found.state_dir, runvil);
    assert_eq!(
        found.discovery_file,
        runvil.join("run").join("gateway.json")
    );
    assert_eq!(
        found.instance_lock,
        runvil.join("run").join("gateway.instance.lock")
    );
    assert_eq!(
        found.launch_lock,
        runvil.join("run").join("gateway.json.lock")
    );
    assert_eq!(found.log_file, runvil.join("logs").join("gateway.log"));
    assert_eq!(found.settings_file, runvil.join("gateway.toml"));
    assert_eq!(found.state_file(), runvil.join("gateway.state.toml"));
    assert_eq!(found.llama_dir, runvil.join("llama.cpp"));
    assert_eq!(found.models_dir, runvil.join("models"));
    assert_eq!(found.runtime_dir, runvil.join("runtime"));
    assert_eq!(
        found.hf_cache,
        home.join(".cache").join("huggingface").join("hub")
    );
}

#[test]
fn every_place_is_listed() {
    let found = places(&[(HOME_VARIABLE, "home")]).unwrap();
    let all = found.all();
    // The program's 13, LM Studio's 3, Ollama's 1 and Hermes' 2.
    assert_eq!(all.len(), 19);
    let paths: Vec<PathBuf> = all.into_iter().map(|place| place.path).collect();
    for path in [
        &found.home,
        &found.hf_cache,
        &found.models_dir,
        &found.llama_dir,
        &found.settings_file,
        &found.runtime_dir,
        &found.launch_lock,
        &found.others.lm_studio_settings,
        &found.others.hermes_root,
    ]
    .into_iter()
    .chain(&found.others.lm_studio)
    .chain(&found.others.ollama)
    .chain(&found.others.hermes_models)
    {
        assert!(paths.contains(path), "{} missing", path.display());
    }
}

#[test]
fn hf_hub_cache_wins_over_hf_home() {
    let found = places(&[
        (HOME_VARIABLE, "home"),
        ("HF_HUB_CACHE", "hub-cache"),
        ("HF_HOME", "hf-home"),
    ])
    .unwrap();
    assert_eq!(found.hf_cache, PathBuf::from("hub-cache"));
}

#[test]
fn hf_home_gives_its_hub_folder() {
    let found = places(&[(HOME_VARIABLE, "home"), ("HF_HOME", "hf-home")]).unwrap();
    assert_eq!(found.hf_cache, Path::new("hf-home").join("hub"));
}

#[test]
fn empty_variables_count_as_not_set() {
    let found = places(&[
        (HOME_VARIABLE, "home"),
        ("HF_HUB_CACHE", ""),
        ("HF_HOME", ""),
    ])
    .unwrap();
    assert_eq!(
        found.hf_cache,
        Path::new("home")
            .join(".cache")
            .join("huggingface")
            .join("hub")
    );
    assert_eq!(places(&[(HOME_VARIABLE, "")]), Err(NoHome));
}

#[test]
fn a_missing_home_is_an_error_naming_the_variable() {
    let error = places(&[]).unwrap_err();
    assert!(error.to_string().contains(HOME_VARIABLE));
}

#[test]
fn rotated_logs_and_new_discovery_files_sit_in_listed_folders() {
    let found = places(&[(HOME_VARIABLE, "home")]).unwrap();
    assert_eq!(found.rotated_log(3), found.logs_dir.join("gateway.log.3"));
    assert_eq!(
        found.discovery_temp(42, 7),
        found.run_dir.join("gateway.json.42-7.rv-tmp")
    );
}

#[test]
fn companions_sit_beside_a_settings_file_named_elsewhere() {
    let elsewhere = Path::new("x").join("work.toml");
    let found = places(&[(HOME_VARIABLE, "home")])
        .unwrap()
        .with_settings_file(elsewhere.clone());
    assert_eq!(found.state_file(), Path::new("x").join("work.state.toml"));
    assert_eq!(
        Places::first_run_temp(&elsewhere, 9),
        Path::new("x").join("work.toml.9.rv-tmp")
    );
}

#[test]
fn s2_16_c12_4_the_settings_place_llama_cpp_and_the_models() {
    let found = places(&[(HOME_VARIABLE, "home")]).unwrap();
    let cache = PathBuf::from("cache");
    let moved = found.clone().with_folders(&Placed {
        cache_dir: Some(cache.clone()),
        ..Placed::default()
    });
    assert_eq!(moved.llama_dir, cache.join("llama.cpp"));
    assert_eq!(moved.models_dir, cache.join("models"));
    assert_eq!(
        moved.llama_work_dir("staging"),
        cache.join("llama.cpp.staging")
    );
    assert_eq!(moved.hf_cache, found.hf_cache);
    let both = found.with_folders(&Placed {
        cache_dir: Some(cache.clone()),
        model_storage_dir: Some(PathBuf::from("store")),
        hf_cache: Some(PathBuf::from("hub")),
        scan_dirs: Vec::new(),
    });
    assert_eq!(both.llama_dir, cache.join("llama.cpp"));
    assert_eq!(both.models_dir, PathBuf::from("store"));
    assert_eq!(both.hf_cache, PathBuf::from("hub"));
}

#[test]
fn r41_3_scan_folders_are_places_the_safeguard_checks() {
    let found = places(&[(HOME_VARIABLE, "home")]).unwrap();
    let first = PathBuf::from("scan-one");
    let second = Path::new("home").join("models");
    let with = found.with_folders(&Placed {
        scan_dirs: vec![first.clone(), second.clone()],
        ..Placed::default()
    });
    assert_eq!(with.scan_dirs, [first.clone(), second.clone()]);
    let scan: Vec<PathBuf> = with
        .all()
        .into_iter()
        .filter(|place| place.name == "scan folder")
        .map(|place| place.path)
        .collect();
    assert_eq!(scan, [first, second]);
}
