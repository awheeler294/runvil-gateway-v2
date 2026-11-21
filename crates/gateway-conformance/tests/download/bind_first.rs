//! Answering first, downloading and loading later (C-2.3): with the start-up
//! model's download held back, the Gateway still publishes `gateway.json`
//! within Workshop's limit and answers its routes at once.

use std::time::{Duration, Instant};

use gateway_conformance::discovery::{LIVE_TIMEOUT, wait_until_live};
use gateway_conformance::http::{post, request};
use gateway_fakes::hf::HfConfig;
use serde_json::{Value, json};

use super::tests::{BACKGROUND, FILE, MODEL, command, finish, requests_ending, setup, target};

#[test]
fn c2_3_a_held_back_download_does_not_delay_publication_or_answers() {
    // One byte a second: the model file never arrives during the test.
    let config = HfConfig {
        bytes_per_second: Some(1),
        ..HfConfig::default()
    };
    let setup = setup("c2_3_a_held_back_download", 100_000, &config, "");
    let home = &setup.home;
    let mut gateway = command(home).spawn().unwrap();
    // Live (gateway.json written, `/health` 200) within Workshop's 30 s.
    let found = wait_until_live(home, &mut gateway, LIVE_TIMEOUT).unwrap();
    let bearer = found.bearer();
    // The download has begun, and is held back.
    let started = Instant::now();
    while requests_ending(home, &format!("/{FILE}")).is_empty() {
        assert!(started.elapsed() < BACKGROUND, "the download never began");
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(!target(home).exists());
    // The model list and an admin route answer meanwhile.
    let models = request(found.port, "GET", "/v1/models", &[&bearer]).unwrap();
    assert_eq!(models.status, 200, "{}", models.text());
    assert_eq!(models.json().unwrap()["object"], "list");
    let status = request(found.port, "GET", "/admin/status", &[&bearer]).unwrap();
    assert_eq!(status.status, 200, "{}", status.text());
    assert_eq!(status.json().unwrap()["loading_models"], json!([MODEL]));
    // The configured model that is not ready yet answers 503, not 404.
    let body = json!({
        "model": MODEL,
        "messages": [{"role": "user", "content": "hi"}],
    })
    .to_string();
    let chat = post(found.port, "/v1/chat/completions", &[&bearer], &body).unwrap();
    assert_eq!(chat.status, 503, "{}", chat.text());
    let envelope: Value = chat.json().unwrap();
    assert_eq!(envelope["error"]["code"], "model_provisioning");
    // No model server was started before the model's file was there.
    let state = home.root().join("llama-state");
    assert!(gateway_fakes::llama::runs(&state).unwrap().is_empty());
    assert!(gateway.is_running());
    finish(setup, gateway);
}
