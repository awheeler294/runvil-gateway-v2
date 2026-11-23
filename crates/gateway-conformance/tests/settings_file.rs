//! Where the settings file is found and the first-run default (C-12.1,
//! C-3.2, C-12.4): the contract's places, not a folder of the Gateway's own.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::{Duration, Instant};

    use gateway_conformance::discovery::{
        LIVE_TIMEOUT, discovery_path, log_path, settings_path, start_live,
    };
    use gateway_conformance::http::request;
    use gateway_conformance::{GatewayCommand, NO_HF, TestHome};

    /// For a Gateway expected to stop by itself.
    const EXIT_TIMEOUT: Duration = Duration::from_secs(30);

    fn log(home: &TestHome) -> String {
        fs::read_to_string(log_path(home)).unwrap_or_default()
    }

    /// Waits until the log holds `text`.
    fn wait_for_log(home: &TestHome, text: &str) {
        let deadline = Instant::now() + LIVE_TIMEOUT;
        while !log(home).contains(text) {
            assert!(
                Instant::now() < deadline,
                "the log never said {text:?}:\n{}",
                log(home)
            );
            thread::sleep(Duration::from_millis(25));
        }
    }

    /// A settings file at `path` with the key `key`, Hugging Face off this
    /// computer and a profile loading nothing.
    fn write_settings(path: &Path, key: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"{key}\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n\n[[profile]]\nname = \"default\"\nmodels = []\n"
        );
        fs::write(path, text).unwrap();
    }

    /// Starts `command`, checks the key it published, and stops it.
    fn serves_with_key(home: &TestHome, command: GatewayCommand<'_>, key: &str) {
        let (gateway, found) = start_live(home, command).unwrap();
        assert_eq!(found.api_key, key);
        gateway.kill().unwrap();
    }

    #[test]
    fn c12_1_c3_2_c12_4_a_bare_first_run_writes_gateway_toml_in_runvil() {
        let home = TestHome::new("c12_1_c3_2_c12_4_a_bare_first_run_writes_gateway_toml_in_runvil")
            .unwrap();
        let runvil = home.home().join(".runvil");
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home).first_run()).unwrap();
        // The first-run model cannot load: there is no model server program.
        wait_for_log(&home, "cannot reach GitHub");
        let written = fs::read_to_string(runvil.join("gateway.toml")).unwrap();
        assert!(written.starts_with("config-version = 0\n"), "{written}");
        assert!(written.contains("bind = \"127.0.0.1:0\"\n"), "{written}");
        assert!(written.contains("trust_loopback = true\n"), "{written}");
        assert!(
            written.contains(&format!("api_key = \"{}\"\n", found.api_key)),
            "{written}"
        );
        assert!(
            written.contains("[[profile]]\nname = \"default\"\n"),
            "{written}"
        );
        assert_eq!(
            fs::read_to_string(runvil.join("gateway.state.toml")).unwrap(),
            "active_profile = \"default\"\n"
        );
        let answer = request(found.port, "GET", "/admin/status", &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        // Nothing was downloaded into the models folder (C-12.4), and the
        // Gateway made no folder of its own.
        let models = runvil.join("models");
        assert!(fs::read_dir(&models).map_or(true, |mut entries| entries.next().is_none()));
        assert!(!runvil.join("gateway-v2").exists());
        gateway.kill().unwrap();
        // The first-run files are never replaced. (Hugging Face is kept off
        // this computer for the start that may now load the model.)
        let kept = format!("{written}\n[hf]\nbase_url = \"{NO_HF}\"\n");
        fs::write(runvil.join("gateway.toml"), &kept).unwrap();
        fs::write(runvil.join("gateway.state.toml"), "").unwrap();
        let (gateway, again) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        assert_eq!(again.api_key, found.api_key);
        assert_eq!(
            fs::read_to_string(runvil.join("gateway.toml")).unwrap(),
            kept
        );
        assert_eq!(
            fs::read_to_string(runvil.join("gateway.state.toml")).unwrap(),
            ""
        );
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    #[test]
    fn c12_1_the_settings_file_is_found_in_the_contracts_order() {
        let home =
            TestHome::new("c12_1_the_settings_file_is_found_in_the_contracts_order").unwrap();
        // The harness writes the default file (`<home>/.runvil/gateway.toml`).
        let (gateway, default) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        gateway.kill().unwrap();
        assert!(
            fs::read_to_string(settings_path(&home))
                .unwrap()
                .contains(&default.api_key)
        );
        // `gateway.toml` in the working folder wins over it.
        write_settings(&home.root().join("gateway.toml"), "working-folder-key");
        serves_with_key(&home, GatewayCommand::new(&home), "working-folder-key");
        // `RUNVIL_GATEWAY_CONFIG` naming an existing file wins over both.
        let named: PathBuf = home.root().join("named").join("my.toml");
        write_settings(&named, "variable-key");
        let with_variable = || GatewayCommand::new(&home).env("RUNVIL_GATEWAY_CONFIG", &named);
        serves_with_key(&home, with_variable(), "variable-key");
        // `--config` wins over everything.
        let flagged = home.root().join("flagged.toml");
        write_settings(&flagged, "flag-key");
        serves_with_key(
            &home,
            with_variable().arg("--config").arg(&flagged),
            "flag-key",
        );
        // A variable naming no file is passed over.
        let missing = home.root().join("missing.toml");
        let command = GatewayCommand::new(&home).env("RUNVIL_GATEWAY_CONFIG", &missing);
        serves_with_key(&home, command, "working-folder-key");
        assert!(!missing.exists());
        home.remove().unwrap();
    }

    #[test]
    fn c12_1_c12_5_config_naming_a_missing_file_stops_with_the_reason_in_the_log() {
        let home = TestHome::new(
            "c12_1_c12_5_config_naming_a_missing_file_stops_with_the_reason_in_the_log",
        )
        .unwrap();
        let missing = home.root().join("missing.toml");
        let finished = GatewayCommand::new(&home)
            .arg("--config")
            .arg(&missing)
            .run(EXIT_TIMEOUT)
            .unwrap();
        assert!(!finished.status.success());
        let text = log(&home);
        assert!(
            text.contains(&format!("cannot read config file {}", missing.display())),
            "{text}"
        );
        assert!(!missing.exists(), "no first-run file is written there");
        assert!(!discovery_path(&home).exists());
        home.remove().unwrap();
    }

    #[test]
    fn c12_1_c12_5_a_settings_file_over_1_mib_stops_with_the_reason_in_the_log() {
        let home = TestHome::new(
            "c12_1_c12_5_a_settings_file_over_1_mib_stops_with_the_reason_in_the_log",
        )
        .unwrap();
        let path = settings_path(&home);
        write_settings(&path, "big-key");
        let text = fs::read_to_string(&path).unwrap() + "# " + &"x".repeat(1 << 20) + "\n";
        fs::write(&path, text).unwrap();
        let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
        assert!(!finished.status.success());
        let said = log(&home);
        assert!(
            said.contains(&format!(
                "cannot read config file {}: the file is larger than 1 MiB",
                path.display()
            )),
            "{said}"
        );
        assert!(!discovery_path(&home).exists());
        home.remove().unwrap();
    }
}
