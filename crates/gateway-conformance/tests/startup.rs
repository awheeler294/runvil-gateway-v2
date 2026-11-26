//! Start-up and the log: `--version`, failures before serving, rotation,
//! a launch that lost the instance lock, and keys kept out of the log
//! (C-3.6, C-12.5, S-1.1, S-3.15, S-21.1).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::net::TcpListener;
    use std::time::Duration;

    use gateway_conformance::discovery::{
        discovery_path, log_path, run_dir, settings_path, start_live,
    };
    use gateway_conformance::http::{RawConnection, request};
    use gateway_conformance::{GatewayCommand, TestHome};

    /// For a Gateway expected to stop by itself.
    const EXIT_TIMEOUT: Duration = Duration::from_secs(30);

    fn rotated(home: &TestHome, n: usize) -> std::path::PathBuf {
        log_path(home).with_file_name(format!("gateway.log.{n}"))
    }

    #[test]
    fn c3_6_version_prints_the_name_and_version_and_touches_nothing() {
        let home =
            TestHome::new("c3_6_version_prints_the_name_and_version_and_touches_nothing").unwrap();
        // As a first run, so the harness writes no settings file either.
        let finished = GatewayCommand::new(&home)
            .first_run()
            .arg("--version")
            .run(EXIT_TIMEOUT)
            .unwrap();
        assert!(finished.status.success(), "{}", finished.stderr);
        assert_eq!(finished.stdout, "runvil-gateway 0.4.0-dev\n");
        assert!(!home.home().join(".runvil").exists());
        home.remove().unwrap();
    }

    #[test]
    fn c12_5_s1_1_a_broken_settings_file_is_logged_and_nothing_is_published() {
        // Old bug https://github.com/cppalliance/runvil-gateway/issues/10:
        // an empty key must be refused naming `server.api_key` (S-2.5).
        let home =
            TestHome::new("c12_5_s1_1_a_broken_settings_file_is_logged_and_nothing_is_published")
                .unwrap();
        let path = settings_path(&home);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = "config-version = 0\n[server]\napi_key = \"\"\n[hf]\nbase_url = \"http://127.0.0.1:0\"\n";
        fs::write(&path, text).unwrap();
        let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
        assert!(!finished.status.success());
        let log = fs::read_to_string(log_path(&home)).unwrap();
        assert!(log.contains("server.api_key must not be empty"), "{log}");
        assert!(log.contains("gateway.toml"), "{log}");
        assert!(finished.stdout.contains("server.api_key must not be empty"));
        assert!(!discovery_path(&home).exists());
        home.remove().unwrap();
    }

    #[test]
    fn s1_1_a_bind_failure_is_logged_with_its_cause_and_nothing_is_published() {
        let home =
            TestHome::new("s1_1_a_bind_failure_is_logged_with_its_cause_and_nothing_is_published")
                .unwrap();
        let taken = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        let path = settings_path(&home);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!("config-version = 0\n[server]\nbind = \"127.0.0.1:{port}\"\napi_key = \"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\"\n[hf]\nbase_url = \"http://127.0.0.1:0\"\n"),
        )
        .unwrap();
        // Without a tray: a Gateway showing one stays in it (S-1.28,
        // tests/serving_stopped.rs).
        let finished = GatewayCommand::new(&home)
            .arg("--no-tray")
            .run(EXIT_TIMEOUT)
            .unwrap();
        drop(taken);
        assert!(!finished.status.success());
        let log = fs::read_to_string(log_path(&home)).unwrap();
        let line = log
            .lines()
            .find(|line| line.contains(&format!("cannot listen on 127.0.0.1:{port}: ")))
            .unwrap_or_else(|| panic!("no bind failure with its cause in:\n{log}"));
        assert!(line.contains("ERROR"), "{line}");
        assert!(!discovery_path(&home).exists());
        home.remove().unwrap();
    }

    #[test]
    fn c12_5_s21_1_each_start_rotates_the_log_and_keeps_five() {
        let home = TestHome::new("c12_5_s21_1_each_start_rotates_the_log_and_keeps_five").unwrap();
        let log = log_path(&home);
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        fs::write(&log, "run 0\n").unwrap();
        for n in 1..=5 {
            fs::write(rotated(&home, n), format!("run {n}\n")).unwrap();
        }
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        let finished = gateway.kill().unwrap();
        for n in 1..=5 {
            assert_eq!(
                fs::read_to_string(rotated(&home, n)).unwrap(),
                format!("run {}\n", n - 1)
            );
        }
        assert!(!rotated(&home, 6).exists());
        let current = fs::read_to_string(&log).unwrap();
        let serving = format!("serving on http://127.0.0.1:{}", found.port);
        assert!(current.contains(&serving), "{current}");
        assert!(!current.contains("run 0"), "{current}");
        // The same stream goes to standard output.
        assert!(finished.stdout.contains(&serving), "{}", finished.stdout);
        home.remove().unwrap();
    }

    #[test]
    fn s1_1_c3_3_c3_5_a_launch_that_lost_the_lock_leaves_the_running_gateways_log_alone() {
        let home =
            TestHome::new("s1_1_c3_3_a_launch_that_lost_the_lock_leaves_the_log_alone").unwrap();
        // At debug level the first Gateway logs every request, so it writes
        // again after the second launch.
        let first = GatewayCommand::new(&home).env("RUST_LOG", "debug");
        let (gateway, found) = start_live(&home, first).unwrap();
        let second = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
        let after = fs::read_to_string(log_path(&home)).unwrap();
        // D-105: none of the second launch's lines is in the log, and the
        // log was not rotated.
        for line in ["gateway.instance.lock", "this launch does not serve"] {
            assert!(!after.contains(line), "{line:?} in:\n{after}");
        }
        assert!(!rotated(&home, 1).exists());
        assert!(second.status.success(), "{}", second.stderr);
        assert!(!second.stdout.contains("serving on"), "{}", second.stdout);
        // Its lines went to standard error only.
        assert!(
            second.stderr.contains("this launch does not serve"),
            "{}",
            second.stderr
        );
        assert!(
            !second.stdout.contains("this launch does not serve"),
            "{}",
            second.stdout
        );
        // The first Gateway still serves and still owns the discovery file.
        let answer = request(found.port, "GET", "/health", &[]).unwrap();
        assert_eq!(answer.status, 200);
        let published = fs::read_to_string(discovery_path(&home)).unwrap();
        assert!(
            published.contains(&format!("\"pid\":{}", gateway.id())),
            "{published}"
        );
        gateway.kill().unwrap();
        // The first Gateway went on writing its own log.
        let last = fs::read_to_string(log_path(&home)).unwrap();
        assert!(last.starts_with(&after), "after:\n{after}\nlast:\n{last}");
        assert!(
            last[after.len()..].contains("GET /health 200"),
            "last:\n{last}"
        );
        home.remove().unwrap();
    }

    #[test]
    fn s1_1_a_failure_before_logging_starts_goes_to_standard_error_only() {
        let home =
            TestHome::new("s1_1_a_failure_before_logging_starts_goes_to_standard_error_only")
                .unwrap();
        // A file where the run folder belongs: the instance lock cannot be
        // taken, so start-up fails at step 2, before logging (D-105).
        let run = run_dir(&home);
        fs::create_dir_all(run.parent().unwrap()).unwrap();
        fs::write(&run, "not a folder").unwrap();
        let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
        assert!(!finished.status.success());
        assert!(
            finished.stderr.contains("cannot make the run folder"),
            "{}",
            finished.stderr
        );
        assert!(finished.stderr.contains("ERROR"), "{}", finished.stderr);
        assert!(
            !finished.stdout.contains("cannot make the run folder"),
            "{}",
            finished.stdout
        );
        assert!(!log_path(&home).exists());
        assert!(!discovery_path(&home).exists());
        home.remove().unwrap();
    }

    #[test]
    fn s3_15_keys_and_credential_headers_never_reach_the_log() {
        let home = TestHome::new("s3_15_keys_and_credential_headers_never_reach_the_log").unwrap();
        let command = GatewayCommand::new(&home).env("RUST_LOG", "trace");
        let (gateway, found) = start_live(&home, command).unwrap();
        let key = found.api_key.clone();
        let cookie = "session-cookie-value-0123";
        for headers in [
            vec![found.bearer()],
            vec![format!("x-api-key: {key}")],
            vec![format!("Cookie: session={cookie}")],
            vec!["Authorization: Bearer some-other-secret-0123".to_owned()],
        ] {
            let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
            request(found.port, "GET", "/v1/models", &headers).unwrap();
        }
        let mut connection = RawConnection::open(found.port).unwrap();
        connection
            .send(&format!(
                "GET /v1/models?api_key={key} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
                found.port
            ))
            .unwrap();
        connection.read_response().unwrap();
        // The request's path is logged, so the key in it must be hidden by
        // its exact value.
        let answer = request(found.port, "GET", &format!("/v1/models/{key}"), &[]).unwrap();
        assert_eq!(answer.status, 404);
        let finished = gateway.kill().unwrap();
        let log = fs::read_to_string(log_path(&home)).unwrap();
        assert!(
            log.contains("GET /v1/models/<redacted> 404"),
            "the path with the key was not logged hidden:\n{log}"
        );
        for text in [&log, &finished.stdout] {
            for secret in [key.as_str(), cookie, "some-other-secret-0123"] {
                assert!(!text.contains(secret), "{secret} reached the log:\n{text}");
            }
        }
        home.remove().unwrap();
    }

    #[test]
    fn s3_15_a_wrongly_written_key_is_not_quoted_in_the_log() {
        let home = TestHome::new("s3_15_a_wrongly_written_key_is_not_quoted_in_the_log").unwrap();
        let path = settings_path(&home);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = "config-version = 0\n[server]\napi_key = 918273645546372819\n[hf]\nbase_url = \"http://127.0.0.1:0\"\n";
        fs::write(&path, text).unwrap();
        let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
        assert!(!finished.status.success());
        let log = fs::read_to_string(log_path(&home)).unwrap();
        assert!(log.contains("server.api_key"), "{log}");
        for text in [&log, &finished.stdout, &finished.stderr] {
            assert!(!text.contains("918273645546372819"), "{text}");
        }
        assert!(!discovery_path(&home).exists());
        home.remove().unwrap();
    }
}
