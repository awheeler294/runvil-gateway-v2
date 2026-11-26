//! Serving stopped on an error (S-1.28, S-1.1's errors; D-133, D-135): a
//! listener that cannot be bound at start-up keeps a Gateway showing a tray
//! in it until Quit, and a Gateway without a tray exits at once, non-zero.
//! While it stays it lets go of the instance lock (C-3.3), so a fresh
//! Gateway can start (C-3.8), and it leaves by itself once one has.
//! Test builds show no icon: they keep a stand-in tray that stays as the
//! real one does (16.23), so its staying is seen from outside here. The
//! tray's two lines are tested inside the code, and by hand (CLAUDE.md).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::net::TcpListener;
    use std::thread;
    use std::time::{Duration, Instant};

    use gateway_conformance::discovery::{
        LOCK_RELEASE_TIMEOUT, discovery_path, lock_file_within, log_path, run_dir, settings_path,
        start_live,
    };
    use gateway_conformance::http::post_shutdown;
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};

    /// For a Gateway expected to stop by itself, or to reach a log line.
    const TIMEOUT: Duration = Duration::from_secs(30);

    /// The log's words once serving stopped with the tray shown.
    const HELD: &str = "the tray shows it until Quit";

    /// The log's words once it let go of the instance lock.
    const LET_GO: &str = "let go of gateway.json and the instance lock";

    /// The log's words as it leaves for another Gateway.
    const LEAVES: &str = "another Gateway took the instance lock";

    /// Writes settings that listen on `port` of `127.0.0.1`.
    fn settings_on(home: &TestHome, port: u16) {
        let path = settings_path(home);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!(
                "config-version = 0\n[server]\nbind = \"127.0.0.1:{port}\"\napi_key = \"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\"\n[hf]\nbase_url = \"http://127.0.0.1:0\"\n"
            ),
        )
        .unwrap();
    }

    /// The log once it holds `text`; fails when the Gateway exits first or
    /// the line does not come in time.
    fn wait_for_log(home: &TestHome, gateway: &mut RunningGateway, text: &str) -> String {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let log = fs::read_to_string(log_path(home)).unwrap_or_default();
            if log.contains(text) {
                return log;
            }
            assert!(
                gateway.is_running(),
                "the Gateway exited before logging {text:?}:\n{log}"
            );
            assert!(
                Instant::now() < deadline,
                "no {text:?} within {TIMEOUT:?}:\n{log}"
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn s1_28_s1_1_a_bind_failure_with_the_tray_stays_in_the_tray() {
        let home = TestHome::new("s1_28_s1_1_bind_failure_with_the_tray_stays").unwrap();
        let taken = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        settings_on(&home, port);
        // Workshop's launch: no arguments, so the tray (C-3.2, C-3.9).
        let mut gateway = GatewayCommand::new(&home).spawn().unwrap();
        let log = wait_for_log(&home, &mut gateway, HELD);
        // The full reason, with its cause, is in the log at error level;
        // the reason line's words too.
        let line = log
            .lines()
            .find(|line| line.contains(HELD))
            .unwrap_or_else(|| panic!("no held line in:\n{log}"));
        assert!(line.contains("ERROR"), "{line}");
        assert!(
            line.contains(&format!("cannot listen on 127.0.0.1:{port}: ")),
            "{line}"
        );
        assert!(line.contains(&format!("Port {port} is in use")), "{line}");
        // It stays: it does not exit by itself.
        thread::sleep(Duration::from_secs(2));
        assert!(gateway.is_running(), "it exited:\n{log}");
        assert!(!discovery_path(&home).exists());
        drop(gateway.kill().unwrap());
        drop(taken);
        home.remove().unwrap();
    }

    #[test]
    fn s1_28_s1_1_without_a_tray_a_bind_failure_exits_at_once_non_zero() {
        let taken = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        for (n, flag) in ["--no-tray", "--print-url"].into_iter().enumerate() {
            let home = TestHome::new(&format!("s1_28_without_a_tray_exits_{n}")).unwrap();
            settings_on(&home, port);
            let finished = GatewayCommand::new(&home).arg(flag).run(TIMEOUT).unwrap();
            assert!(!finished.status.success(), "{flag}: {finished:?}");
            let log = fs::read_to_string(log_path(&home)).unwrap();
            assert!(
                log.contains(&format!("cannot listen on 127.0.0.1:{port}: ")),
                "{flag}: {log}"
            );
            assert!(!log.contains(HELD), "{flag}: {log}");
            assert!(!discovery_path(&home).exists(), "{flag}");
            home.remove().unwrap();
        }
        drop(taken);
    }

    #[test]
    fn s1_28_ctrl_c_ends_a_gateway_held_in_the_tray_with_a_non_zero_status() {
        // Quit is the tray's own way out (tested inside and by hand); Ctrl+C
        // ends the wait the same way, and the exit says serving failed.
        let home = TestHome::new("s1_28_ctrl_c_ends_a_held_gateway").unwrap();
        let taken = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        settings_on(&home, port);
        let mut gateway = GatewayCommand::new(&home)
            .in_own_console(env!("CARGO_BIN_EXE_ctrl-c"))
            .spawn()
            .unwrap();
        wait_for_log(&home, &mut gateway, HELD);
        gateway.ctrl_c().unwrap();
        let finished = gateway.wait(TIMEOUT).unwrap();
        assert!(!finished.status.success(), "{finished:?}");
        assert_ne!(finished.status.code(), Some(3), "{finished:?}");
        let log = fs::read_to_string(log_path(&home)).unwrap();
        assert!(log.contains("Ctrl+C asked the Gateway to stop"), "{log}");
        assert!(!discovery_path(&home).exists());
        drop(taken);
        home.remove().unwrap();
    }

    #[test]
    fn s1_28_c3_3_a_stopped_gateway_lets_go_of_the_lock_and_leaves_when_it_is_taken() {
        let home = TestHome::new("s1_28_c3_3_lets_go_of_the_lock").unwrap();
        let taken = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        settings_on(&home, port);
        let mut gateway = GatewayCommand::new(&home).spawn().unwrap();
        wait_for_log(&home, &mut gateway, LET_GO);
        assert!(gateway.is_running());
        // The lock is free: another process takes it, as a fresh Gateway
        // would (C-3.3)...
        let lock = run_dir(&home).join("gateway.instance.lock");
        let held = lock_file_within(&lock, LOCK_RELEASE_TIMEOUT)
            .unwrap()
            .expect("the stopped Gateway kept the instance lock");
        // ...and the stopped one leaves by itself, non-zero.
        let finished = gateway.wait(TIMEOUT).unwrap();
        assert!(!finished.status.success(), "{finished:?}");
        assert!(finished.stdout.contains(LEAVES), "{}", finished.stdout);
        assert!(!discovery_path(&home).exists());
        drop(held);
        drop(taken);
        home.remove().unwrap();
    }

    #[test]
    fn s1_28_c3_8_c1_2_a_fresh_gateway_serves_and_the_stopped_one_leaves() {
        // As Workshop's relaunch (C-3.8) or the owner starting it again,
        // once the cause is gone.
        let home = TestHome::new("s1_28_c3_8_a_fresh_gateway_serves").unwrap();
        let taken = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        settings_on(&home, port);
        let mut stopped = GatewayCommand::new(&home).spawn().unwrap();
        wait_for_log(&home, &mut stopped, LET_GO);
        // The cause is gone: the fresh one gets a free port.
        settings_on(&home, 0);
        let (fresh, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        let finished = stopped.wait(TIMEOUT).unwrap();
        assert!(!finished.status.success(), "{finished:?}");
        assert!(finished.stdout.contains(LEAVES), "{}", finished.stdout);
        // The fresh one's gateway.json was left alone.
        let text = fs::read(discovery_path(&home)).unwrap();
        let now = gateway_conformance::discovery::Discovery::parse(&text).unwrap();
        assert_eq!(now.pid, fresh.id());
        assert_eq!(now.port, found.port);
        let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
        assert_eq!(answer.status, 202, "{}", answer.text());
        let ended = fresh.wait(TIMEOUT).unwrap();
        assert!(ended.status.success(), "{ended:?}");
        drop(taken);
        home.remove().unwrap();
    }
}
