//! The install command and the settings file (S-1.6, S-2.16): it reads
//! the settings file for `[local] cache_dir` but never writes one, and a
//! `--config` naming a missing file is a failure (exit 1), as for a start
//! (OVERNIGHT-DECISIONS.md 81).

use gateway_conformance::discovery::{log_path, settings_path};
use gateway_conformance::{GatewayCommand, TestHome};
use gateway_fakes::llama;

use super::command::{RUN, folder, install, written_settings};
use super::tests::{own, with_github};

#[test]
fn s1_6_install_command_never_writes_a_first_run_settings_file() {
    // No settings file: the default folders, and no first-run file.
    let home = TestHome::new("s1_6_no_first_run_file").unwrap();
    let finished = GatewayCommand::new(&home)
        .arg("--install-llama-cpp")
        .first_run()
        .run(RUN)
        .unwrap();
    assert_eq!(finished.status.code(), Some(1), "{}", finished.stdout);
    assert!(
        finished.stdout.contains("cannot reach GitHub"),
        "{}",
        finished.stdout
    );
    assert!(!settings_path(&home).exists());
    assert!(!own(&home).join("gateway.state.toml").exists());
    assert!(!folder(&home).exists());
    assert!(!log_path(&home).exists());
    home.remove().unwrap();
}

#[test]
fn s1_6_s2_16_install_goes_into_the_cache_dir_setting() {
    let (home, server, _) = with_github("s1_6_cache_dir", |_, _| {});
    let cache = home.root().join("cache");
    let toml_path = cache.display().to_string().replace('\\', "/");
    written_settings(&home, &format!("cache_dir = \"{toml_path}\""));
    let finished = install(&home, Some(&server), &[]);
    assert_eq!(finished.status.code(), Some(0), "{}", finished.stdout);
    let program = cache.join("llama.cpp").join(llama::program_name());
    assert!(program.is_file(), "{}", finished.stdout);
    assert!(
        finished
            .stdout
            .contains(&format!("installed: {}", program.display())),
        "{}",
        finished.stdout
    );
    assert!(!folder(&home).exists());
    server.stop().unwrap();
    home.remove().unwrap();
}

#[test]
fn s1_6_config_naming_a_missing_file_exits_1() {
    let home = TestHome::new("s1_6_missing_config").unwrap();
    let missing = home.root().join("missing.toml");
    let finished = install(&home, None, &["--config", missing.to_str().unwrap()]);
    assert_eq!(finished.status.code(), Some(1), "{}", finished.stdout);
    assert!(
        finished.stdout.contains("missing.toml"),
        "{}",
        finished.stdout
    );
    assert!(!missing.exists());
    assert!(!folder(&home).exists());
    home.remove().unwrap();
}
