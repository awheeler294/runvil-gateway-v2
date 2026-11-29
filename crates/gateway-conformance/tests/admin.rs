//! The model list and Workshop's admin routes: `/v1/models`,
//! `/admin/profiles`, `/admin/status` and the `/admin/progress` event
//! stream (C-5.1, C-7.1, C-7.2, C-7.4).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use gateway_conformance::discovery::{Discovery, start_live};
    use gateway_conformance::events::EventStream;
    use gateway_conformance::http::{RawResponse, post_shutdown, request};
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};
    use serde_json::{Value, json};

    /// How long a block the Gateway sends at once may take to arrive.
    const AT_ONCE: Duration = Duration::from_secs(5);
    /// How long the heartbeat may take: its 15 s, with room for a busy
    /// computer.
    const HEARTBEAT_LIMIT: Duration = Duration::from_secs(30);
    /// For a Gateway expected to stop by itself.
    const EXIT_TIMEOUT: Duration = Duration::from_secs(30);

    fn start(test: &str) -> (TestHome, RunningGateway, Discovery) {
        let home = TestHome::new(test).unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        (home, gateway, found)
    }

    fn finish(home: TestHome, gateway: RunningGateway) {
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    /// Checks `answer` is the 401 envelope for a missing key (C-10.1).
    fn assert_missing_key(answer: &RawResponse) {
        assert_eq!(answer.status, 401, "{}", answer.text());
        assert_eq!(
            answer.json().unwrap()["error"]["code"],
            json!("unauthorized")
        );
    }

    #[test]
    fn c5_1_the_model_list_is_a_list_framed_by_content_length() {
        let (home, gateway, found) =
            start("c5_1_the_model_list_is_a_list_framed_by_content_length");
        // `request` fails on a response without `Content-Length` (C-2.2).
        let answer = request(found.port, "GET", "/v1/models", &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.header("content-type"), Some("application/json"));
        // No model can answer yet, so the list is empty (S-9.1: only
        // models that can answer now).
        assert_eq!(
            answer.json().unwrap(),
            json!({"object": "list", "data": []})
        );
        // A program on this computer reads it without a key too (C-10.2).
        let keyless = request(found.port, "GET", "/v1/models", &[]).unwrap();
        assert_eq!(keyless.status, 200, "{}", keyless.text());
        assert_eq!(keyless.json().unwrap(), answer.json().unwrap());
        finish(home, gateway);
    }

    #[test]
    fn c7_1_profiles_lists_every_profile_for_key_holders() {
        let (home, gateway, found) = start("c7_1_profiles_lists_every_profile_for_key_holders");
        let answer = request(found.port, "GET", "/admin/profiles", &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.header("content-type"), Some("application/json"));
        assert_eq!(answer.json().unwrap(), json!({"profiles": ["default"]}));
        assert_missing_key(&request(found.port, "GET", "/admin/profiles", &[]).unwrap());
        let wrong = request(
            found.port,
            "GET",
            "/admin/profiles",
            &["Authorization: Bearer wrong"],
        )
        .unwrap();
        assert_eq!(wrong.status, 401);
        finish(home, gateway);
    }

    #[test]
    fn c7_2_status_names_the_running_profile_and_the_progress() {
        let (home, gateway, found) =
            start("c7_2_status_names_the_running_profile_and_the_progress");
        let answer = request(found.port, "GET", "/admin/status", &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.header("content-type"), Some("application/json"));
        let status = answer.json().unwrap();
        assert_eq!(status["profile"], json!("default"));
        assert_eq!(status["progress"], json!({"busy": false, "text": ""}));
        assert_missing_key(&request(found.port, "GET", "/admin/status", &[]).unwrap());
        finish(home, gateway);
    }

    #[test]
    fn s4_14_status_gives_the_gateway_s_version() {
        let (home, gateway, found) = start("s4_14_status_gives_the_gateway_s_version");
        let answer = request(found.port, "GET", "/admin/status", &[&found.bearer()]).unwrap();
        let status = answer.json().unwrap();
        assert_eq!(status["version"], json!(found.version));
        // There is no version route of its own (S-4.17).
        let answer = request(found.port, "GET", "/version", &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 404);
        finish(home, gateway);
    }

    /// The JSON of a `data:` block.
    fn data(block: &str) -> Value {
        let json = block
            .strip_prefix("data: ")
            .unwrap_or_else(|| panic!("not a data block: {block:?}"));
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn c7_4_progress_sends_the_snapshot_at_once_then_heartbeats_until_shutdown() {
        let (home, gateway, found) =
            start("c7_4_progress_sends_the_snapshot_at_once_then_heartbeats_until_shutdown");
        let mut events =
            EventStream::open(found.port, "/admin/progress", &[&found.bearer()]).unwrap();
        let head = events.head();
        assert_eq!(head.status, 200, "{:?}", head.headers);
        assert_eq!(head.header("content-type"), Some("text/event-stream"));
        let first = events.next_block(AT_ONCE).unwrap().unwrap();
        assert!(first.len() <= 1024 * 1024);
        assert_eq!(data(&first), json!({"busy": false, "text": ""}));
        let started = Instant::now();
        let heartbeat = events.next_block(HEARTBEAT_LIMIT).unwrap().unwrap();
        assert_eq!(heartbeat, ": heartbeat");
        assert!(
            started.elapsed() >= Duration::from_secs(10),
            "the heartbeat came after only {:?}",
            started.elapsed()
        );
        // The stream never ends by itself; the shutdown ends it.
        let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
        assert_eq!(answer.status, 202);
        assert_eq!(events.next_block(EXIT_TIMEOUT).unwrap(), None);
        let finished = gateway.wait(EXIT_TIMEOUT).unwrap();
        assert!(finished.status.success(), "{}", finished.stdout);
        home.remove().unwrap();
    }

    #[test]
    fn c7_4_progress_needs_the_key() {
        let (home, gateway, found) = start("c7_4_progress_needs_the_key");
        let events = EventStream::open(found.port, "/admin/progress", &[]).unwrap();
        assert_missing_key(events.head());
        finish(home, gateway);
    }
}
