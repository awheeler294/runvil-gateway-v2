//! The command line from outside (C-3.6): `--help`, the `diagnostics`
//! report (S-1.27), starting without a home folder (the old bug
//! https://github.com/cppalliance/runvil-gateway/issues/2), and which
//! launches show the tray (C-3.2, C-3.6, C-3.9): test builds log the icon as left out instead of showing it; and
//! Ctrl+C stopping a Gateway cleanly (S-1.24, C-3.6, C-3.7), sent by the
//! `ctrl-c` helper to the test's own Gateway alone.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use gateway_conformance::discovery::{discovery_path, log_path, settings_path, start_live};
    use gateway_conformance::http::post_shutdown;
    use gateway_conformance::{Finished, GatewayCommand, TestHome};
    use serde_json::{Value, json};

    /// For a Gateway expected to stop by itself.
    const EXIT_TIMEOUT: Duration = Duration::from_secs(30);

    /// Every file and folder under `root`, sorted.
    fn tree(root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path.clone());
                }
                found.push(path);
            }
        }
        found.sort();
        found
    }

    /// The report a finished `diagnostics` run printed.
    fn report(finished: &Finished) -> Value {
        assert!(finished.status.success(), "{}", finished.stderr);
        serde_json::from_str(&finished.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", finished.stdout))
    }

    /// `{"path", "exists"}` for `path`.
    fn spot(path: &Path, exists: bool) -> Value {
        json!({"path": path.display().to_string(), "exists": exists})
    }

    /// The five rotated logs of S-21.1, none there yet.
    fn no_rotated_logs(home: &TestHome) -> Value {
        let log = log_path(home);
        (1..=5)
            .map(|n| spot(&log.with_file_name(format!("gateway.log.{n}")), false))
            .collect()
    }

    #[test]
    fn c3_6_help_prints_usage_naming_every_option_and_touches_nothing() {
        let home = TestHome::new("c3_6_help_prints_usage_naming_every_option").unwrap();
        let finished = GatewayCommand::new(&home)
            .first_run()
            .arg("--help")
            .run(EXIT_TIMEOUT)
            .unwrap();
        assert!(finished.status.success(), "{}", finished.stderr);
        for word in [
            "Usage:",
            "diagnostics",
            "--config",
            "--profile",
            "--no-tray",
            "--print-url",
            "--browser",
            "--login",
            "--help",
            "--version",
        ] {
            assert!(
                finished.stdout.contains(word),
                "{word}: {}",
                finished.stdout
            );
        }
        assert!(
            !finished.stdout.contains("--vulkan-probe"),
            "{}",
            finished.stdout
        );
        assert!(!home.home().join(".runvil").exists());
        home.remove().unwrap();
    }

    #[test]
    fn s12_5_the_hidden_vulkan_probe_switch_runs_without_a_home() {
        let home = TestHome::new("s12_5_hidden_vulkan_probe").unwrap();
        let folder = home.root().join("empty");
        fs::create_dir_all(&folder).unwrap();
        let finished = GatewayCommand::new(&home)
            .without_home()
            .arg("--vulkan-probe")
            .arg(&folder)
            .run(EXIT_TIMEOUT)
            .unwrap();
        assert!(!finished.status.success());
        assert!(
            finished
                .stderr
                .contains("the Vulkan libraries could not be loaded"),
            "{}",
            finished.stderr
        );
        assert!(!home.home().join(".runvil").exists());
        home.remove().unwrap();
    }

    #[test]
    fn s12_5_the_hidden_vulkan_probe_reads_llama_cpps_libraries() {
        use gateway_fakes::ggml::{self, Device as ProbeDevice};

        let home = TestHome::new("s12_5_hidden_vulkan_probe_libraries").unwrap();
        let folder = home.root().join("llama-bin");
        fs::create_dir_all(&folder).unwrap();
        let control_path = home.root().join("ggml-control.json");
        ggml::install(
            &folder,
            &control_path,
            &ggml::Control::devices(&[
                ProbeDevice {
                    index: 0,
                    integrated: Some(true),
                    free: 100,
                    total: 50,
                    name: "Raw AMD name".to_owned(),
                    description: Some("AMD Radeon 780M".to_owned()),
                },
                ProbeDevice {
                    index: 1,
                    integrated: None,
                    free: 10,
                    total: 20,
                    name: "Intel Arc 140V".to_owned(),
                    description: None,
                },
            ]),
        )
        .unwrap();
        let finished = GatewayCommand::new(&home)
            .without_home()
            .arg("--vulkan-probe")
            .arg(&folder)
            .env(ggml::CONTROL_VARIABLE, &control_path)
            .run(EXIT_TIMEOUT)
            .unwrap();
        assert!(finished.status.success(), "{}", finished.stderr);
        assert_eq!(
            finished.stdout,
            "runvil-vulkan-device\t0\t1\t100\t50\tAMD Radeon 780M\n\
             runvil-vulkan-device\t1\t-\t10\t20\tIntel Arc 140V\n"
        );
        assert!(finished.stderr.is_empty(), "{}", finished.stderr);
        let runs = ggml::runs(&control_path).unwrap();
        assert_eq!(runs.len(), 1, "{runs:?}");
        assert_eq!(runs[0][0], "--vulkan-probe");
        assert_eq!(Path::new(&runs[0][1]), folder);
        assert!(!home.home().join(".runvil").exists());
        home.remove().unwrap();
    }

    #[test]
    fn s12_5_r41_safeguard_refuses_a_vulkan_probe_folder_outside_the_temporary_folder() {
        let home = TestHome::new("s12_5_r41_probe_outside_temporary_folder").unwrap();
        let outside = home
            .root()
            .parent()
            .unwrap()
            .join("rgw-vulkan-probe-outside");
        let finished = GatewayCommand::new(&home)
            .without_home()
            .arg("--vulkan-probe")
            .arg(&outside)
            .run(EXIT_TIMEOUT)
            .unwrap();
        assert!(!finished.status.success(), "{}", finished.stderr);
        assert!(!finished.stderr.trim().is_empty(), "no message");
        for line in finished.stderr.lines() {
            assert!(line.starts_with("test safeguard: "), "{line}");
        }
        assert!(
            finished
                .stderr
                .contains("the Vulkan probe folder named with --vulkan-probe"),
            "{}",
            finished.stderr
        );
        assert!(!home.home().join(".runvil").exists());
        home.remove().unwrap();
    }

    #[test]
    fn s1_27_c3_6_diagnostics_before_a_first_run_reports_the_places_and_touches_nothing() {
        let home = TestHome::new("s1_27_c3_6_diagnostics_before_a_first_run").unwrap();
        let before = tree(home.root());
        let finished = GatewayCommand::new(&home)
            .first_run()
            .arg("diagnostics")
            .run(EXIT_TIMEOUT)
            .unwrap();
        let report = report(&finished);
        let state_dir = home.home().join(".runvil");
        assert_eq!(
            report,
            json!({
                "state_dir": state_dir.display().to_string(),
                "config": spot(&settings_path(&home), false),
                "logs": {
                    "current": spot(&log_path(&home), false),
                    "retained": no_rotated_logs(&home),
                },
                "connection_file": spot(&discovery_path(&home), false),
                "running": false,
                "version": "0.4.0-dev",
            })
        );
        assert_eq!(tree(home.root()), before, "diagnostics changed a file");
        home.remove().unwrap();
    }

    #[test]
    fn s1_27_c3_6_diagnostics_reports_a_running_gateway_in_order_without_its_key() {
        let home = TestHome::new("s1_27_c3_6_diagnostics_reports_a_live_gateway").unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        let log_before = fs::read_to_string(log_path(&home)).unwrap();
        let finished = GatewayCommand::new(&home)
            .arg("diagnostics")
            .run(EXIT_TIMEOUT)
            .unwrap();
        let printed = finished.stdout.clone();
        let report = report(&finished);
        assert_eq!(report["config"], spot(&settings_path(&home), true));
        assert_eq!(report["logs"]["current"], spot(&log_path(&home), true));
        assert_eq!(report["logs"]["retained"], no_rotated_logs(&home));
        assert_eq!(
            report["connection_file"],
            spot(&discovery_path(&home), true)
        );
        assert_eq!(report["running"], json!(true));
        assert_eq!(report["version"], json!("0.4.0-dev"));
        // The fields come in the spec's order (S-1.27).
        let at = |key: &str| {
            printed
                .find(&format!("\n  \"{key}\":"))
                .unwrap_or_else(|| panic!("{key} is not a top-level field: {printed}"))
        };
        let order = [
            "state_dir",
            "config",
            "logs",
            "connection_file",
            "running",
            "version",
        ];
        assert!(
            order.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
            "{printed}"
        );
        assert!(!printed.contains(&found.api_key), "{printed}");
        // It neither rotated nor rewrote the log.
        let log_after = fs::read_to_string(log_path(&home)).unwrap();
        assert!(log_after.starts_with(&log_before));
        assert!(!log_path(&home).with_file_name("gateway.log.1").exists());
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    #[test]
    fn s1_27_diagnostics_reports_the_settings_file_config_names() {
        let home = TestHome::new("s1_27_diagnostics_reports_the_named_file").unwrap();
        let named = home.root().join("elsewhere.toml");
        let before = GatewayCommand::new(&home)
            .first_run()
            .arg("--config")
            .arg(&named)
            .arg("diagnostics");
        let after = GatewayCommand::new(&home)
            .first_run()
            .arg("diagnostics")
            .arg("--config")
            .arg(&named);
        for command in [before, after] {
            let report = report(&command.run(EXIT_TIMEOUT).unwrap());
            assert_eq!(report["config"], spot(&named, false));
        }
        assert!(!named.exists());
        home.remove().unwrap();
    }

    /// The report never reads the settings file's contents (S-1.27): one
    /// that cannot be read as settings still gives a report and status 0.
    #[test]
    fn s1_27_diagnostics_does_not_read_the_settings() {
        let home = TestHome::new("s1_27_diagnostics_does_not_read_the_settings").unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        let broken = "[server\napi_key = = \"not settings\"\n";
        fs::write(&settings, broken).unwrap();
        let finished = GatewayCommand::new(&home)
            .arg("diagnostics")
            .run(EXIT_TIMEOUT)
            .unwrap();
        let report = report(&finished);
        assert_eq!(report["config"], spot(&settings, true));
        assert_eq!(report["running"], json!(false));
        assert!(
            !finished.stdout.contains("not settings"),
            "{}",
            finished.stdout
        );
        assert_eq!(fs::read_to_string(&settings).unwrap(), broken);
        home.remove().unwrap();
    }

    /// A `gateway.json` left behind by a Gateway that no longer runs is
    /// stale (C-1.4, C-3.5): the report says `"running": false` and leaves
    /// the file where it is.
    #[test]
    fn s1_27_c1_4_diagnostics_reports_a_stale_gateway_json_as_not_running() {
        let home = TestHome::new("s1_27_c1_4_diagnostics_stale_gateway_json").unwrap();
        let (gateway, _found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        gateway.kill().unwrap();
        let left = fs::read(discovery_path(&home)).unwrap();
        let report = report(
            &GatewayCommand::new(&home)
                .arg("diagnostics")
                .run(EXIT_TIMEOUT)
                .unwrap(),
        );
        assert_eq!(
            report["connection_file"],
            spot(&discovery_path(&home), true)
        );
        assert_eq!(report["running"], json!(false));
        assert_eq!(fs::read(discovery_path(&home)).unwrap(), left);
        home.remove().unwrap();
    }

    /// C-3.6 has `--help` but no `help` subcommand: `help` is an unknown
    /// argument, refused with a usage error, and `--help` does not offer it.
    #[test]
    fn c3_6_help_is_not_a_subcommand() {
        let home = TestHome::new("c3_6_help_is_not_a_subcommand").unwrap();
        let run = |arg: &str| {
            GatewayCommand::new(&home)
                .first_run()
                .arg(arg)
                .run(EXIT_TIMEOUT)
                .unwrap()
        };
        let refused = run("help");
        assert_eq!(refused.status.code(), Some(2), "{}", refused.stdout);
        assert!(refused.stderr.contains("help"), "{}", refused.stderr);
        let usage = run("--help");
        assert!(usage.status.success(), "{}", usage.stderr);
        assert!(
            !usage
                .stdout
                .lines()
                .any(|line| line.trim_start().starts_with("help")),
            "{}",
            usage.stdout
        );
        assert!(!home.home().join(".runvil").exists());
        home.remove().unwrap();
    }

    /// The old bug runvil-gateway#2
    /// (https://github.com/cppalliance/runvil-gateway/issues/2): with no
    /// home folder, even `--help` and the diagnostics report failed. They
    /// need none (C-3.6, S-1.27): a place that cannot be worked out is
    /// `null`. Serving still needs one and says so on standard error, the
    /// log having nowhere to go (S-1.1).
    #[test]
    fn s1_27_c3_6_help_version_and_diagnostics_work_without_a_home_folder() {
        let home = TestHome::new("s1_27_c3_6_without_a_home_folder").unwrap();
        let run = |arg: &str| {
            GatewayCommand::new(&home)
                .without_home()
                .arg(arg)
                .run(EXIT_TIMEOUT)
                .unwrap()
        };
        let help = run("--help");
        assert!(help.status.success(), "{}", help.stderr);
        assert!(help.stdout.contains("Usage:"), "{}", help.stdout);
        let version = run("--version");
        assert!(version.status.success(), "{}", version.stderr);
        assert_eq!(version.stdout, "runvil-gateway 0.4.0-dev\n");
        let nowhere = json!({"path": null, "exists": false});
        assert_eq!(
            report(&run("diagnostics")),
            json!({
                "state_dir": null,
                "config": nowhere,
                "logs": {"current": nowhere, "retained": [nowhere, nowhere, nowhere, nowhere, nowhere]},
                "connection_file": nowhere,
                "running": false,
                "version": "0.4.0-dev",
            })
        );
        let serving = GatewayCommand::new(&home)
            .without_home()
            .run(EXIT_TIMEOUT)
            .unwrap();
        assert!(!serving.status.success());
        assert!(
            serving.stderr.contains("the home folder is unknown"),
            "{}",
            serving.stderr
        );
        assert!(!home.home().join(".runvil").exists());
        home.remove().unwrap();
    }

    /// Serves with `args` until `POST /shutdown`, then gives the log.
    fn served_log(home: &TestHome, args: &[&str]) -> String {
        let command = args
            .iter()
            .fold(GatewayCommand::new(home), GatewayCommand::arg);
        let (gateway, found) = start_live(home, command).unwrap();
        let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
        assert_eq!(answer.status, 202, "{}", answer.text());
        let finished = gateway.wait(EXIT_TIMEOUT).unwrap();
        assert!(finished.status.success(), "{}", finished.stdout);
        assert!(!discovery_path(home).exists());
        fs::read_to_string(log_path(home)).unwrap()
    }

    /// The log line of a test build that would show the tray (C-3.9): test
    /// builds never show an icon (R-41).
    const TRAY_LEFT_OUT: &str = "the tray icon is left out in test builds (R-41)";

    #[test]
    fn c3_6_no_tray_is_accepted_and_the_gateway_serves() {
        let home = TestHome::new("c3_6_no_tray_is_accepted").unwrap();
        let log = served_log(&home, &["--no-tray"]);
        assert!(log.contains("no tray icon (--no-tray)"), "{log}");
        assert!(!log.contains(TRAY_LEFT_OUT), "{log}");
        home.remove().unwrap();
    }

    #[test]
    fn c3_6_print_url_serves_headless_without_a_tray() {
        let home = TestHome::new("c3_6_print_url_serves_headless").unwrap();
        let log = served_log(&home, &["--print-url"]);
        assert!(
            log.contains("no tray icon (--print-url serves headless)"),
            "{log}"
        );
        assert!(!log.contains(TRAY_LEFT_OUT), "{log}");
        home.remove().unwrap();
    }

    #[test]
    fn c3_2_c3_9_workshops_launch_with_no_arguments_serves_with_the_tray() {
        let home = TestHome::new("c3_2_no_arguments_has_the_tray").unwrap();
        for args in [&[][..], &["--browser"], &["--login"]] {
            let log = served_log(&home, args);
            assert!(log.contains(TRAY_LEFT_OUT), "{args:?}: {log}");
            assert!(!log.contains("no tray icon"), "{args:?}: {log}");
        }
        home.remove().unwrap();
    }

    /// Ctrl+C stops the Gateway with the same stop sequence as every other
    /// way (S-1.24, C-3.7): exit status 0, `gateway.json` removed. The
    /// Gateway gets a console and a process group of its own, and the
    /// `ctrl-c` helper sends the event only to that group, after checking
    /// that only the Gateway and itself share that console.
    #[test]
    fn s1_24_c3_6_c3_7_ctrl_c_stops_the_gateway_cleanly() {
        let home = TestHome::new("s1_24_c3_6_c3_7_ctrl_c_stops_cleanly").unwrap();
        let command = GatewayCommand::new(&home)
            .in_own_console(env!("CARGO_BIN_EXE_ctrl-c"))
            .arg("--no-tray");
        let (mut gateway, _) = start_live(&home, command).unwrap();
        gateway.ctrl_c().unwrap();
        let finished = gateway.wait(EXIT_TIMEOUT).unwrap();
        assert!(finished.status.success(), "{finished:?}");
        assert!(!discovery_path(&home).exists());
        let log = fs::read_to_string(log_path(&home)).unwrap();
        assert!(log.contains("Ctrl+C asked the Gateway to stop"), "{log}");
        home.remove().unwrap();
    }

    /// `SIGTERM` runs the same clean stop sequence as Ctrl+C (S-1.24):
    /// exit status 0, the discovery file removed, and the shutdown logged.
    #[test]
    #[cfg(unix)]
    fn s1_24_sigterm_stops_the_gateway_cleanly() {
        let home = TestHome::new("s1_24_sigterm_stops_cleanly").unwrap();
        let command = GatewayCommand::new(&home)
            .in_own_console(env!("CARGO_BIN_EXE_ctrl-c"))
            .arg("--no-tray");
        let (mut gateway, _) = start_live(&home, command).unwrap();
        gateway.sigterm().unwrap();
        let finished = gateway.wait(EXIT_TIMEOUT).unwrap();
        assert!(finished.status.success(), "{finished:?}");
        assert!(!discovery_path(&home).exists());
        let log = fs::read_to_string(log_path(&home)).unwrap();
        assert!(log.contains("SIGTERM asked the Gateway to stop"), "{log}");
        assert!(log.contains("shutting down"), "{log}");
        assert!(log.contains("stopped"), "{log}");
        home.remove().unwrap();
    }
}
