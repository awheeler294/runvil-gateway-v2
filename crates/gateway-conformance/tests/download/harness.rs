//! The harness refuses to start a Gateway that could reach the real Hugging
//! Face: a settings file naming no Hugging Face address or one off this
//! computer, or a first run that could find a model server program; and the
//! real network unless the test runner allows it (R-47).

use std::fs;
use std::path::Path;

use gateway_conformance::discovery::settings_path;
use gateway_conformance::{GatewayCommand, HarnessError, NETWORK_VARIABLE, TestHome, fake_exe};

use super::tests::command;

/// Checks `started` was refused for the Hugging Face rule.
fn assert_refused(started: Result<gateway_conformance::RunningGateway, HarnessError>) {
    match started {
        Err(refused @ HarnessError::HfOffThisComputer(_)) => {
            assert!(
                refused.to_string().contains("real Hugging Face"),
                "{refused}"
            );
        }
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(mut gateway) => {
            let _ = gateway.is_running();
            drop(gateway);
            panic!("a Gateway that could reach the real Hugging Face was started");
        }
    }
}

#[test]
fn harness_refuses_a_settings_file_without_a_local_hugging_face_address() {
    let home = TestHome::new("harness_refuses_a_settings_file_without_local_hf").unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let program = fake_exe("fake-llama-server").unwrap();
    let program = program.display().to_string().replace('\\', "/");
    for text in [
        "[server]\napi_key = \"k\"\n".to_owned(),
        "[server]\napi_key = \"k\"\n[hf]\nbase_url = \"https://huggingface.co\"\n".to_owned(),
        format!("[server]\napi_key = \"k\"\n[local]\nllama_server_path = \"{program}\"\n"),
    ] {
        fs::write(&settings, &text).unwrap();
        assert_refused(GatewayCommand::new(&home).spawn());
        // A first run does not skip the check of a file that is there.
        assert_refused(GatewayCommand::new(&home).first_run().spawn());
    }
    home.remove().unwrap();
}

#[test]
fn harness_refuses_a_first_run_that_could_find_a_model_server_program() {
    let home = TestHome::new("harness_refuses_a_first_run_with_a_program").unwrap();
    let settings = settings_path(&home);
    // RUNVIL_LLAMA_SERVER.
    assert_refused(command(&home).first_run().spawn());
    // A PATH of the test's own.
    let path = home.root().join("bin");
    assert_refused(
        GatewayCommand::new(&home)
            .first_run()
            .env("PATH", &path)
            .spawn(),
    );
    // GitHub at an address that could answer (the automatic install).
    let github = "http://127.0.0.1:9";
    let started = GatewayCommand::new(&home)
        .first_run()
        .env("RUNVIL_GITHUB_API_URL", github)
        .spawn();
    assert_refused(started);
    // An install already in its own llama.cpp folder.
    let llama = settings.parent().unwrap().join("llama.cpp");
    fs::create_dir_all(&llama).unwrap();
    fs::write(llama.join("llama-server.exe"), b"").unwrap();
    assert_refused(GatewayCommand::new(&home).first_run().spawn());
    fs::remove_dir_all(&llama).unwrap();
    assert!(!Path::new(&settings).exists());
    home.remove().unwrap();
}

#[test]
fn harness_refuses_the_real_network_unless_the_test_runner_allows_it() {
    if std::env::var_os(NETWORK_VARIABLE).as_deref() == Some(std::ffi::OsStr::new("1")) {
        eprintln!("skipped: {NETWORK_VARIABLE}=1 allows the real network on this runner");
        return;
    }
    let home = TestHome::new("harness_refuses_the_real_network").unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(&settings, "[server]\napi_key = \"k\"\n").unwrap();
    match GatewayCommand::new(&home).real_network().spawn() {
        Err(refused @ HarnessError::NetworkNotAllowed) => {
            assert!(refused.to_string().contains(NETWORK_VARIABLE), "{refused}");
        }
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(gateway) => {
            drop(gateway);
            panic!("a Gateway on the real network was started without {NETWORK_VARIABLE}=1");
        }
    }
    home.remove().unwrap();
}

#[test]
fn harness_refuses_the_real_network_without_the_place_check() {
    let home = TestHome::new("harness_refuses_network_without_place_check").unwrap();
    let started = GatewayCommand::new(&home)
        .real_network()
        .skip_place_check_for_safeguard_test()
        .spawn();
    match started {
        Err(HarnessError::NetworkWithoutPlaceCheck) => {}
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(gateway) => {
            drop(gateway);
            panic!("a Gateway on the real network was started without the place check");
        }
    }
    home.remove().unwrap();
}
