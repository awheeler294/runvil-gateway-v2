//! Launching as Workshop does: detached with no arguments and no output
//! streams, two launches at once, a launch that has to wait, and coming
//! back after being killed (C-3.2, C-3.5, C-3.8).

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
    use gateway_conformance::http::request;
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};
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

    /// Waits until the log holds `text`.
    fn wait_for_log(home: &TestHome, text: &str) {
        let deadline = Instant::now() + LIVE_TIMEOUT;
        while !log(home).contains(text) {
            assert!(
                Instant::now() < deadline,
                "the log never said {text:?}:\n{}",
                log(home)
            );
            thread::sleep(POLL);
        }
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
        let home =
            TestHome::new("c3_2_c12_5_a_detached_launch_that_fails_says_why_in_the_log").unwrap();
        let path = settings_path(&home);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = "[server]\napi_key = \"\"\n[hf]\nbase_url = \"http://127.0.0.1:0\"\n";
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

    #[test]
    fn c3_5_a_launch_that_never_sees_a_live_gateway_gives_up_after_30_seconds() {
        let home =
            TestHome::new("c3_5_a_launch_that_never_sees_a_live_gateway_gives_up_after_30_seconds")
                .unwrap();
        // Something that is not a Gateway holds the lock.
        let held = try_lock_file(&instance_lock(&home)).unwrap().unwrap();
        let started = Instant::now();
        let finished = workshop(&home).run(EXIT_TIMEOUT).unwrap();
        let elapsed = started.elapsed();
        drop(held);
        assert!(!finished.status.success());
        assert!(
            elapsed >= Duration::from_secs(29),
            "gave up after {elapsed:?}"
        );
        let text = log(&home);
        assert!(text.contains("no live gateway.json appeared"), "{text}");
        assert!(text.contains("ERROR"), "{text}");
        assert!(!discovery_path(&home).exists());
        assert_eq!(servings(&home), 0, "{text}");
        home.remove().unwrap();
    }

    #[test]
    fn c3_8_a_waiting_launch_serves_once_the_lock_comes_free() {
        let home = TestHome::new("c3_8_a_waiting_launch_serves_once_the_lock_comes_free").unwrap();
        // As a killed Gateway's lock that Windows frees a moment late.
        let held = try_lock_file(&instance_lock(&home)).unwrap().unwrap();
        let mut gateway = workshop(&home).spawn().unwrap();
        wait_for_log(&home, "waiting up to 30 seconds");
        drop(held);
        let found = wait_until_live(&home, &mut gateway, LIVE_TIMEOUT).unwrap();
        assert_eq!(found.pid, gateway.id());
        assert_eq!(servings(&home), 1, "{}", log(&home));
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
