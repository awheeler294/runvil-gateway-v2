//! Launching as Workshop does: detached with no arguments and no output
//! streams, two launches at once, a launch that has to wait, and coming
//! back after being killed, and a Gateway left running that a new Workshop
//! attaches to (C-1.4, C-3.2, C-3.5, C-3.8).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::thread;
    use std::time::{Duration, Instant};

    use gateway_conformance::discovery::{
        Discovery, LIVE_TIMEOUT, discovery_path, log_path, run_dir, settings_path, start_live,
        try_lock_file, wait_until_live,
    };
    use gateway_conformance::http::{RawConnection, request};
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome, gateway_exe};
    use serde_json::json;

    /// For a launch expected to stop by itself: the 30 s wait and more.
    const EXIT_TIMEOUT: Duration = Duration::from_secs(60);
    /// How often a file is looked at while waiting.
    const POLL: Duration = Duration::from_millis(25);

    fn workshop(home: &TestHome) -> GatewayCommand<'_> {
        GatewayCommand::new(home).like_workshop()
    }

    fn instance_lock(home: &TestHome) -> PathBuf {
        run_dir(home).join("gateway.instance.lock")
    }

    fn log(home: &TestHome) -> String {
        fs::read_to_string(log_path(home)).unwrap_or_default()
    }

    /// How many launches served, as the log tells.
    fn servings(home: &TestHome) -> usize {
        log(home).matches("serving on http://").count()
    }

    #[test]
    fn c3_2_a_bare_detached_launch_with_null_streams_publishes_gateway_json() {
        let home =
            TestHome::new("c3_2_a_bare_detached_launch_with_null_streams_publishes_gateway_json")
                .unwrap();
        let started = Instant::now();
        // Workshop's exact flags, breakaway included. The Gateway may then
        // be outside the test runner's job, so it is stopped by its handle
        // at the end, by `start_live` if it never goes live, and by
        // dropping it if an assertion fails.
        let command = workshop(&home).with_workshops_exact_flags();
        let (gateway, found) = start_live(&home, command).unwrap();
        assert!(started.elapsed() < LIVE_TIMEOUT);
        assert_eq!(found.pid, gateway.id());
        assert!(settings_path(&home).is_file());
        assert!(log(&home).contains(&format!("serving on http://127.0.0.1:{}", found.port)));
        let answer = request(found.port, "GET", "/admin/status", &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    #[test]
    fn c3_2_c12_5_a_detached_launch_that_fails_says_why_in_the_log() {
        // Old bug https://github.com/cppalliance/runvil-gateway/issues/10:
        // an empty key must be refused naming `server.api_key` (S-2.5).
        let home =
            TestHome::new("c3_2_c12_5_a_detached_launch_that_fails_says_why_in_the_log").unwrap();
        let path = settings_path(&home);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = "config-version = 0\n[server]\napi_key = \"\"\n[hf]\nbase_url = \"http://127.0.0.1:0\"\n";
        fs::write(&path, text).unwrap();
        let finished = workshop(&home).run(EXIT_TIMEOUT).unwrap();
        assert!(!finished.status.success());
        assert!(
            log(&home).contains("server.api_key must not be empty"),
            "{}",
            log(&home)
        );
        assert!(!discovery_path(&home).exists());
        home.remove().unwrap();
    }

    #[test]
    fn c3_3_c3_5_two_launches_at_once_serve_exactly_one_gateway() {
        let home =
            TestHome::new("c3_3_c3_5_two_launches_at_once_serve_exactly_one_gateway").unwrap();
        let launches = [
            workshop(&home).spawn().unwrap(),
            workshop(&home).spawn().unwrap(),
        ];
        let ids = [launches[0].id(), launches[1].id()];
        let deadline = Instant::now() + LIVE_TIMEOUT;
        let found = loop {
            if let Some(found) = fs::read(discovery_path(&home))
                .ok()
                .and_then(|bytes| Discovery::parse(&bytes))
                && ids.contains(&found.pid)
                && request(found.port, "GET", "/health", &[]).is_ok_and(|a| a.status == 200)
            {
                break found;
            }
            assert!(Instant::now() < deadline, "neither launch went live");
            thread::sleep(POLL);
        };
        let [first, second] = launches;
        let (mut winner, loser) = if found.pid == first.id() {
            (first, second)
        } else {
            (second, first)
        };
        let finished = loser.wait(EXIT_TIMEOUT).unwrap();
        assert!(finished.status.success(), "{}", log(&home));
        assert!(winner.is_running());
        assert_eq!(servings(&home), 1, "{}", log(&home));
        let now = Discovery::parse(&fs::read(discovery_path(&home)).unwrap()).unwrap();
        assert_eq!(now.pid, winner.id());
        winner.kill().unwrap();
        home.remove().unwrap();
    }

    #[test]
    fn c3_5_a_launch_beside_a_live_gateway_exits_0_without_serving() {
        let home =
            TestHome::new("c3_5_a_launch_beside_a_live_gateway_exits_0_without_serving").unwrap();
        let (gateway, found) = start_live(&home, workshop(&home)).unwrap();
        let finished = workshop(&home).run(EXIT_TIMEOUT).unwrap();
        assert!(finished.status.success(), "{}", log(&home));
        assert_eq!(servings(&home), 1, "{}", log(&home));
        let now = Discovery::parse(&fs::read(discovery_path(&home)).unwrap()).unwrap();
        assert_eq!(now, found);
        assert_eq!(
            request(found.port, "GET", "/health", &[]).unwrap().status,
            200
        );
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    /// Applies Workshop's stale rule (C-1.4) to `home`'s `gateway.json`, in
    /// its order, and checks that it attaches to `gateway`: the file parses,
    /// names the running process (the one this test started from the built
    /// program, so that program's name is the process's: `runvil-gateway`),
    /// with a boot identity; `/health` and then `/v1/models` with the file's key
    /// answer on one connection; and the file still names the same process.
    fn assert_workshop_attaches(home: &TestHome, gateway: &mut RunningGateway) -> Discovery {
        let found = Discovery::parse(&fs::read(discovery_path(home)).unwrap())
            .expect("gateway.json does not parse as the contract's six fields");
        assert!(gateway.is_running());
        assert_eq!(found.pid, gateway.id());
        let program = gateway_exe().unwrap();
        let name = program
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_lowercase();
        assert!(
            name == "runvil-gateway.exe" || name == "runvil-gateway",
            "{name}"
        );
        assert_ne!(found.epoch, 0);
        assert!(!found.started_at.trim().is_empty());
        let port = found.port;
        let mut connection = RawConnection::open(port).unwrap();
        connection
            .send(&format!(
                "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: keep-alive\r\n\r\n"
            ))
            .unwrap();
        assert_eq!(connection.read_response().unwrap().status, 200);
        connection
            .send(&format!(
                "GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\n\r\n",
                found.bearer()
            ))
            .unwrap();
        let models = connection.read_response().unwrap();
        assert!(
            (200..300).contains(&models.status),
            "{} {}",
            models.status,
            models.text()
        );
        let again = Discovery::parse(&fs::read(discovery_path(home)).unwrap()).unwrap();
        assert_eq!(again.pid, found.pid);
        assert_eq!(again.epoch, found.epoch);
        found
    }

    #[test]
    fn c1_4_c3_5_a_gateway_left_running_from_an_earlier_session_is_attached_to_and_kept() {
        // Old bug https://github.com/cppalliance/runvil-workshop/issues/6
        // (ISSUES-SURVEY.md): a Gateway left
        // running from an earlier session was not accepted by a new
        // Workshop, which kept launching and retrying. The Gateway left
        // running may have been started by Workshop or directly.
        for (variant, by_workshop) in [("by_workshop", true), ("directly", false)] {
            let home = TestHome::new(&format!(
                "c1_4_c3_5_a_gateway_left_running_from_an_earlier_session_{variant}"
            ))
            .unwrap();
            let first = if by_workshop {
                workshop(&home)
            } else {
                GatewayCommand::new(&home)
            };
            let (mut gateway, found) = start_live(&home, first).unwrap();
            // The new Workshop session reads the file and attaches.
            assert_eq!(assert_workshop_attaches(&home, &mut gateway), found);
            // A launch anyway (C-3.5): it exits 0 and the file still proves
            // the same live Gateway.
            let finished = workshop(&home).run(EXIT_TIMEOUT).unwrap();
            assert!(finished.status.success(), "{variant}: {}", log(&home));
            assert_eq!(servings(&home), 1, "{variant}: {}", log(&home));
            assert_eq!(assert_workshop_attaches(&home, &mut gateway), found);
            gateway.kill().unwrap();
            home.remove().unwrap();
        }
    }

    #[test]
    fn c3_5_s1_1_a_launch_that_never_sees_a_live_gateway_gives_up_after_30_seconds() {
        let home =
            TestHome::new("c3_5_a_launch_that_never_sees_a_live_gateway_gives_up_after_30_seconds")
                .unwrap();
        // Something that is not a Gateway holds the lock.
        let held = try_lock_file(&instance_lock(&home)).unwrap().unwrap();
        let started = Instant::now();
        // Its output collected, to read its standard error.
        let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
        let elapsed = started.elapsed();
        drop(held);
        assert!(!finished.status.success());
        assert!(
            elapsed >= Duration::from_secs(29),
            "gave up after {elapsed:?}"
        );
        // A failure before logging starts goes to standard error only
        // (S-1.1, D-105): the log is never touched.
        let text = &finished.stderr;
        assert!(text.contains("no live gateway.json appeared"), "{text}");
        assert!(text.contains("ERROR"), "{text}");
        assert!(!log_path(&home).exists(), "{}", log(&home));
        assert!(!discovery_path(&home).exists());
        home.remove().unwrap();
    }

    #[test]
    fn c3_8_s1_1_s21_1_a_waiting_launch_serves_once_the_lock_comes_free_and_rotates_then() {
        let home = TestHome::new("c3_8_a_waiting_launch_serves_once_the_lock_comes_free").unwrap();
        // As a killed Gateway's lock that Windows frees a moment late; its
        // log stays as it left it.
        let held = try_lock_file(&instance_lock(&home)).unwrap().unwrap();
        fs::create_dir_all(log_path(&home).parent().unwrap()).unwrap();
        fs::write(log_path(&home), "the killed Gateway's run\n").unwrap();
        // Its output collected: while it waits, it writes to standard
        // error only (S-1.1, D-105).
        let mut gateway = GatewayCommand::new(&home).spawn().unwrap();
        let deadline = Instant::now() + LIVE_TIMEOUT;
        while !gateway.stderr_so_far().contains("waiting up to 30 seconds") {
            assert!(Instant::now() < deadline, "{}", gateway.stderr_so_far());
            thread::sleep(POLL);
        }
        assert_eq!(log(&home), "the killed Gateway's run\n");
        drop(held);
        let found = wait_until_live(&home, &mut gateway, LIVE_TIMEOUT).unwrap();
        assert_eq!(found.pid, gateway.id());
        assert_eq!(servings(&home), 1, "{}", log(&home));
        // Once it holds the lock, its log starts as any start's does:
        // rotated (S-21.1; LATER.md's "does not rotate" is gone).
        let rotated = log_path(&home).with_file_name("gateway.log.1");
        assert_eq!(
            fs::read_to_string(rotated).unwrap(),
            "the killed Gateway's run\n"
        );
        assert!(!log(&home).contains("the killed Gateway's run"));
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    #[test]
    fn c3_8_a_killed_gateway_relaunched_as_workshop_does_comes_back_with_its_key() {
        let home = TestHome::new(
            "c3_8_a_killed_gateway_relaunched_as_workshop_does_comes_back_with_its_key",
        )
        .unwrap();
        let (gateway, first) = start_live(&home, workshop(&home)).unwrap();
        let killed: RunningGateway = gateway;
        killed.kill().unwrap();
        // A killed Gateway leaves its file behind; Workshop finds it stale,
        // deletes it and launches again at once.
        assert!(discovery_path(&home).exists());
        fs::remove_file(discovery_path(&home)).unwrap();
        let (gateway, second) = start_live(&home, workshop(&home)).unwrap();
        assert_eq!(second.api_key, first.api_key);
        assert_ne!(second.pid, first.pid);
        let settings = fs::read_to_string(settings_path(&home)).unwrap();
        assert!(settings.contains(&first.api_key));
        let status = request(second.port, "GET", "/admin/status", &[&second.bearer()]).unwrap();
        assert_eq!(status.status, 200, "{}", status.text());
        assert_eq!(status.json().unwrap()["profile"], json!("default"));
        gateway.kill().unwrap();
        home.remove().unwrap();
    }
}
