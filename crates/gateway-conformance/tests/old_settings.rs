//! A `gateway.toml` written for the existing Gateway keeps working (C-12.3,
//! S-2.32, the owner's answer of 2026-11-21 to the old bugs
//! https://github.com/cppalliance/runvil/issues/72 and
//! https://github.com/cppalliance/runvil/issues/114),
//! with `${NAME}` values from the environment and the `.env` file beside
//! it (S-2.3); a file that is refused says why in `gateway.log` (C-12.5,
//! https://github.com/cppalliance/runvil/issues/72: an older settings file
//! stopped the Gateway at start).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    use gateway_conformance::discovery::{discovery_path, log_path, settings_path, start_live};
    use gateway_conformance::http::request;
    use gateway_conformance::{GatewayCommand, NO_HF, TestHome};

    /// For a Gateway expected to stop by itself.
    const EXIT_TIMEOUT: Duration = Duration::from_secs(30);

    /// The existing Gateway's format, every key of it (S-2.32).
    const OLD_FORMAT: &str = include_str!("old_settings/old-format.toml");

    /// Writes `text` as the settings file, with Hugging Face off this
    /// computer, and `dot_env` as the `.env` beside it.
    fn write(home: &TestHome, text: &str, dot_env: &str) -> String {
        let path = settings_path(home);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = format!("{text}\n[hf]\nbase_url = \"{NO_HF}\"\n");
        fs::write(&path, &text).unwrap();
        fs::write(dot_env_path(&path), dot_env).unwrap();
        text
    }

    fn dot_env_path(settings: &Path) -> std::path::PathBuf {
        settings.with_file_name(".env")
    }

    fn log(home: &TestHome) -> String {
        fs::read_to_string(log_path(home)).unwrap_or_default()
    }

    #[test]
    fn c12_3_s2_32_s2_3_s2_5_an_old_gateway_toml_keeps_working() {
        let home =
            TestHome::new("c12_3_s2_32_s2_3_s2_5_an_old_gateway_toml_keeps_working").unwrap();
        let written = write(&home, OLD_FORMAT, "# keys\nFROM_ENV=old-key\n");
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        // `api_key = "${FROM_ENV}"` came from `.env`.
        assert_eq!(found.api_key, "old-key");
        let answer = request(found.port, "GET", "/admin/profiles", &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        gateway.kill().unwrap();
        let log = log(&home);
        // Each key with no effect is named once in the log (S-2.5).
        for key in [
            "workshop.open_browser",
            "local.llama_backend",
            "dominion \"gpu0\".fair_scheduling",
            "model \"cloud-chat\".tool_dialect",
            "local_model \"local-chat\".vram_gb",
            "stt_model \"whisper-base\".dominion",
        ] {
            let line = format!("{key} is accepted but has no effect in this Gateway");
            assert_eq!(log.matches(&line).count(), 1, "{line} in:\n{log}");
        }
        // The Gateway never rewrites the file or `.env` (S-2.1, S-2.3).
        assert_eq!(fs::read_to_string(settings_path(&home)).unwrap(), written);
        assert_eq!(
            fs::read_to_string(dot_env_path(&settings_path(&home))).unwrap(),
            "# keys\nFROM_ENV=old-key\n"
        );
        home.remove().unwrap();
    }

    #[test]
    fn s2_3_a_variable_already_set_wins_over_the_dot_env_file() {
        let home = TestHome::new("s2_3_a_variable_already_set_wins_over_the_dot_env_file").unwrap();
        write(
            &home,
            "config-version = 0\n[server]\napi_key = \"${GATEWAY_TEST_KEY}-$${PLAIN}\"\n",
            "GATEWAY_TEST_KEY=from-dot-env\n",
        );
        let command = GatewayCommand::new(&home).env("GATEWAY_TEST_KEY", "from-environment");
        let (gateway, found) = start_live(&home, command).unwrap();
        assert_eq!(found.api_key, "from-environment-${PLAIN}");
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    #[test]
    fn c12_5_s2_4_s2_5_s2_3_a_refused_file_names_every_problem_in_the_log() {
        let home =
            TestHome::new("c12_5_s2_4_s2_5_s2_3_a_refused_file_names_every_problem_in_the_log")
                .unwrap();
        write(
            &home,
            "config-version = 0\n[server]\napi_key = \"${NOT_SET_ANYWHERE}\"\nport = 8080\n\
             [[profile]]\nname = \"default\"\nmodels = [\"missing\"]\n",
            "GOOD=1\nnot a variable\n",
        );
        let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
        assert!(!finished.status.success());
        assert!(!discovery_path(&home).exists());
        let log = log(&home);
        for text in [
            "gateway.toml: 4 problem(s): ",
            ".env (",
            "line 2: expected NAME=value",
            "the variable NOT_SET_ANYWHERE is not set (in server.api_key)",
            "unknown setting server.port",
            "profile \"default\" names \"missing\", which is not a [[local_model]] or [[stt_model]] entry",
        ] {
            assert!(log.contains(text), "{text} not in:\n{log}");
            assert!(
                finished.stdout.contains(text),
                "{text} not on standard output"
            );
        }
        home.remove().unwrap();
    }

    /// Old bug https://github.com/cppalliance/runvil/issues/72: an older
    /// settings file stopped the Gateway at start, the reason only on the
    /// command line. The existing Gateway's files (`config-version = 0`)
    /// keep working (the test above); the documents refuse any other
    /// version, or none (S-2.5), with the reason in the log (C-12.5).
    #[test]
    fn s2_5_c12_5_a_settings_file_with_another_config_version_is_refused_and_the_log_says_why() {
        for (case, top) in [("other", "config-version = 2\n"), ("none", "")] {
            let home = TestHome::new(&format!(
                "s2_5_c12_5_a_settings_file_with_another_config_version_{case}"
            ))
            .unwrap();
            write(
                &home,
                &format!("{top}[server]\napi_key = \"0123456789abcdef\"\n"),
                "",
            );
            let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
            assert!(!finished.status.success(), "{case}");
            assert!(!discovery_path(&home).exists(), "{case}");
            let log = log(&home);
            let line = log
                .lines()
                .find(|line| line.contains("config-version"))
                .unwrap_or_else(|| panic!("{case}: no config-version in:\n{log}"));
            assert!(line.contains("gateway.toml"), "{case}: {line}");
            assert!(
                finished.stdout.contains("config-version"),
                "{case}: {}",
                finished.stdout
            );
            home.remove().unwrap();
        }
    }

    /// The part of old bug
    /// https://github.com/cppalliance/runvil-gateway/issues/10 left from the
    /// first check: a key given as `${NAME}` that turns out empty is refused
    /// with the setting's real name (S-2.5, S-2.3).
    #[test]
    fn s2_5_s2_3_an_api_key_whose_variable_is_empty_is_refused_as_server_api_key_must_not_be_empty()
    {
        let home =
            TestHome::new("s2_5_s2_3_an_api_key_whose_variable_is_empty_is_refused").unwrap();
        write(
            &home,
            "config-version = 0\n[server]\napi_key = \"${GATEWAY_TEST_EMPTY_KEY}\"\n",
            "GATEWAY_TEST_EMPTY_KEY=\n",
        );
        let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
        assert!(!finished.status.success());
        assert!(!discovery_path(&home).exists());
        let log = log(&home);
        assert!(log.contains("server.api_key must not be empty"), "{log}");
        assert!(log.contains("gateway.toml"), "{log}");
        assert!(
            finished.stdout.contains("server.api_key must not be empty"),
            "{}",
            finished.stdout
        );
        home.remove().unwrap();
    }
}
