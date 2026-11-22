//! Stopping: `POST /shutdown` sent as Workshop sends it, the stop sequence,
//! and the discovery file on the way out (C-1.3, C-2.2, C-3.7, S-1.24).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    use gateway_conformance::discovery::{Discovery, discovery_path, log_path, start_live};
    use gateway_conformance::events::EventStream;
    use gateway_conformance::http::{RawConnection, post_shutdown, request};
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};

    /// For a Gateway expected to stop by itself: the 10 s grace and more.
    const EXIT_TIMEOUT: Duration = Duration::from_secs(30);

    fn start(home: &TestHome) -> (RunningGateway, Discovery) {
        start_live(home, GatewayCommand::new(home)).unwrap()
    }

    /// Asks `found`'s Gateway to stop as Workshop does, and expects 202.
    fn shut_down(found: &Discovery) {
        let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
        assert_eq!(answer.status, 202, "{}", answer.text());
    }

    #[test]
    fn c2_2_c3_7_shutdown_sent_as_workshop_sends_it_answers_202_and_stops() {
        let home =
            TestHome::new("c2_2_c3_7_shutdown_sent_as_workshop_sends_it_answers_202_and_stops")
                .unwrap();
        let (gateway, found) = start(&home);
        // Without the key, or with a wrong one, it is refused and nothing
        // stops.
        for key in [None, Some("wrong")] {
            let answer = post_shutdown(found.port, key).unwrap();
            assert_eq!(answer.status, 401, "{key:?}: {}", answer.text());
            assert_eq!(answer.json().unwrap()["error"]["code"], "unauthorized");
        }
        assert_eq!(
            request(found.port, "GET", "/health", &[]).unwrap().status,
            200
        );
        let mut connection = RawConnection::open(found.port).unwrap();
        connection
            .send(&format!(
                "POST /shutdown HTTP/1.0\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\n\r\n",
                found.port, found.api_key
            ))
            .unwrap();
        let answer = connection.read_response().unwrap();
        assert_eq!(answer.status, 202, "{}", answer.text());
        assert!(answer.status_line.starts_with("HTTP/1."));
        assert_eq!(answer.header("content-length"), Some("0"));
        assert!(answer.body.is_empty());
        assert!(connection.is_closed().unwrap());
        let finished = gateway.wait(EXIT_TIMEOUT).unwrap();
        assert!(finished.status.success(), "{}", finished.stdout);
        assert!(!discovery_path(&home).exists());
        // The log says which way the stop was asked for, and from where, so
        // a stop asked by another program is told from the tray's Quit
        // (milestone 12.10).
        let log = fs::read_to_string(log_path(&home)).unwrap();
        let asked = log
            .find("POST /shutdown from 127.0.0.1:")
            .unwrap_or_else(|| panic!("{log}"));
        assert!(log[asked..].contains("asked the Gateway to stop"), "{log}");
        home.remove().unwrap();
    }

    #[test]
    fn s1_24_open_connections_and_streams_do_not_hold_up_the_stop() {
        let home =
            TestHome::new("s1_24_open_connections_and_streams_do_not_hold_up_the_stop").unwrap();
        let (gateway, found) = start(&home);
        let port = found.port;
        // An event stream, which never ends by itself.
        let mut events = EventStream::open(port, "/admin/progress", &[&found.bearer()]).unwrap();
        assert!(events.next_block(EXIT_TIMEOUT).unwrap().is_some());
        // An idle kept-alive connection.
        let mut idle = RawConnection::open(port).unwrap();
        idle.send(&format!(
            "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: keep-alive\r\n\r\n"
        ))
        .unwrap();
        assert_eq!(idle.read_response().unwrap().status, 200);
        // A connection that sent half a request and stalled: it never
        // finishes, so it is dropped after the 10 s grace. This relies on
        // the HTTP server not timing out a half-sent request head within
        // 10 s itself (true with axum 0.8.9, which sets no header-read
        // timer); an upgrade that adds one would make the warning below
        // disappear.
        let mut stalled = RawConnection::open(port).unwrap();
        stalled
            .send("GET /health HTTP/1.1\r\nHost: 127.0.0.1:")
            .unwrap();
        shut_down(&found);
        // The stream ends cleanly at once (a stream cut at the end of the
        // grace would fail to read its last chunk).
        assert_eq!(events.next_block(EXIT_TIMEOUT).unwrap(), None);
        let finished = gateway.wait(EXIT_TIMEOUT).unwrap();
        assert!(finished.status.success(), "{}", finished.stdout);
        assert!(!discovery_path(&home).exists());
        let log = fs::read_to_string(log_path(&home)).unwrap();
        let shutting = log.find("shutting down").unwrap_or_else(|| panic!("{log}"));
        let stopped = log.rfind("stopped").unwrap_or_else(|| panic!("{log}"));
        assert!(shutting < stopped, "{log}");
        assert!(
            log.contains("open connections did not finish within 10 seconds; dropping them"),
            "{log}"
        );
        drop((idle, stalled));
        home.remove().unwrap();
    }

    #[test]
    fn c1_3_a_clean_stop_leaves_a_replacements_gateway_json() {
        let home = TestHome::new("c1_3_a_clean_stop_leaves_a_replacements_gateway_json").unwrap();
        let (gateway, found) = start(&home);
        let path = discovery_path(&home);
        let text = String::from_utf8(found.bytes.clone()).unwrap();
        let replacement = text.replace(
            &format!("\"pid\":{}", found.pid),
            &format!("\"pid\":{}", found.pid.wrapping_add(4)),
        );
        assert_ne!(replacement, text);
        fs::write(&path, &replacement).unwrap();
        shut_down(&found);
        let finished = gateway.wait(EXIT_TIMEOUT).unwrap();
        assert!(finished.status.success(), "{}", finished.stdout);
        assert_eq!(fs::read_to_string(&path).unwrap(), replacement);
        home.remove().unwrap();
    }

    #[test]
    fn c1_3_readers_never_see_half_a_gateway_json_across_restarts() {
        let home =
            TestHome::new("c1_3_readers_never_see_half_a_gateway_json_across_restarts").unwrap();
        let path = discovery_path(&home);
        let done = Arc::new(AtomicBool::new(false));
        let whole = Arc::new(AtomicUsize::new(0));
        let reader = {
            let (done, whole) = (Arc::clone(&done), Arc::clone(&whole));
            thread::spawn(move || {
                let mut broken = Vec::new();
                while !done.load(Ordering::Acquire) {
                    // Missing or in use is fine; a file that reads must parse.
                    if let Ok(bytes) = fs::read(&path) {
                        if Discovery::parse(&bytes).is_some() {
                            whole.fetch_add(1, Ordering::Relaxed);
                        } else {
                            broken.push(bytes);
                        }
                    }
                    thread::yield_now();
                }
                broken
            })
        };
        for _ in 0..3 {
            let (gateway, found) = start(&home);
            shut_down(&found);
            let finished = gateway.wait(EXIT_TIMEOUT).unwrap();
            assert!(finished.status.success(), "{}", finished.stdout);
            assert!(!discovery_path(&home).exists());
        }
        done.store(true, Ordering::Release);
        let broken = reader.join().unwrap();
        assert!(broken.is_empty(), "half-written reads: {broken:?}");
        assert!(whole.load(Ordering::Relaxed) > 0);
        home.remove().unwrap();
    }
}
