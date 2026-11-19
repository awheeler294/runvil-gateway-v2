//! A chat naming the profile's model while it still downloads (C-11.3,
//! S-10.3, S-18.34).

use std::time::{Duration, Instant};

use gateway_conformance::http::post;
use gateway_fakes::hf::HfConfig;
use serde_json::{Value, json};

use super::tests::{BACKGROUND, MODEL, finish, launch, ready_line, setup, wait_for_log};

/// The percentage in `message` when it is the download message with one.
fn percent(message: &str) -> Option<u64> {
    message
        .strip_prefix(&format!("model is downloading: {MODEL} ("))?
        .strip_suffix("% done)")?
        .parse()
        .ok()
}

#[test]
fn c11_3_s10_3_s18_34_a_model_still_downloading_answers_503_model_provisioning() {
    let config = HfConfig {
        bytes_per_second: Some(150_000),
        ..HfConfig::default()
    };
    let setup = setup("s18_34_a_model_still_downloading", 600_000, &config, "");
    let home = &setup.home;
    let (gateway, found) = launch(home);
    let body = json!({
        "model": MODEL,
        "messages": [{"role": "user", "content": "hi"}],
        "stream": true,
    })
    .to_string();
    let started = Instant::now();
    let with_percent = loop {
        let answer = post(
            found.port,
            "/v1/chat/completions",
            &[&found.bearer()],
            &body,
        )
        .unwrap();
        let envelope: Value = answer.json().unwrap();
        if envelope["error"]["code"] == "model_provisioning" {
            assert_eq!(answer.status, 503);
            assert_eq!(answer.header("retry-after"), Some("5"));
            assert_eq!(envelope["error"]["type"], "server_error");
            let message = envelope["error"]["message"].as_str().unwrap().to_owned();
            if message == format!("model is downloading: {MODEL}") {
                // Before its size is known.
            } else if let Some(done) = percent(&message) {
                assert!(done <= 100, "{message}");
                break message;
            } else {
                panic!("unexpected message {message:?}");
            }
        }
        assert!(
            started.elapsed() < BACKGROUND,
            "never model_provisioning with a percentage"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(percent(&with_percent).is_some());
    wait_for_log(home, &ready_line(home));
    finish(setup, gateway);
}
