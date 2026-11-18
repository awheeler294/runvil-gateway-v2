//! A download in `/admin/status` and the progress stream (S-10.24, S-18.35,
//! C-7.4), and the Hugging Face token a start-up download uses (S-18.13,
//! S-17.4, S-3.15).

use std::time::{Duration, Instant};

use gateway_conformance::events::EventStream;
use gateway_conformance::http::request;
use gateway_fakes::hf::HfConfig;
use gateway_fakes::record;
use serde_json::{Value, json};

use super::tests::{
    BACKGROUND, FILE, MODEL, command, finish, hf_root, launch, log, ready_line, requests_ending,
    setup, target, wait_for_log,
};

/// The JSON of a `data:` block.
fn data(block: &str) -> Value {
    let json = block
        .strip_prefix("data: ")
        .unwrap_or_else(|| panic!("not a data block: {block:?}"));
    serde_json::from_str(json).unwrap()
}

/// The percentage in `text` when it is the download text with one.
fn percent(text: &str) -> Option<u64> {
    text.strip_prefix(&format!("Downloading {MODEL} "))?
        .strip_suffix('%')?
        .parse()
        .ok()
}

#[test]
fn s18_35_s10_24_c7_4_a_download_shows_in_status_and_the_progress_stream() {
    let config = HfConfig {
        bytes_per_second: Some(150_000),
        ..HfConfig::default()
    };
    let setup = setup("s18_35_a_download_shows_in_status", 600_000, &config, "");
    let home = &setup.home;
    let (gateway, found) = launch(home);
    let mut events = EventStream::open(found.port, "/admin/progress", &[&found.bearer()]).unwrap();
    // While it downloads, the status lists the model and is busy with it.
    let started = Instant::now();
    let busy = loop {
        let status = request(found.port, "GET", "/admin/status", &[&found.bearer()])
            .unwrap()
            .json()
            .unwrap();
        if status["loading_models"] == json!([MODEL]) {
            break status;
        }
        assert!(
            started.elapsed() < BACKGROUND,
            "never downloading: {status}"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(busy["profile"], "default");
    assert_eq!(busy["progress"]["busy"], true);
    let text = busy["progress"]["text"].as_str().unwrap();
    assert!(text.starts_with(&format!("Downloading {MODEL}")), "{text}");
    // The stream shows percentages that only grow, then idle.
    let mut seen = Vec::new();
    loop {
        let block = events.next_block(BACKGROUND).unwrap().unwrap();
        if block.starts_with(':') {
            continue;
        }
        let summary = data(&block);
        if summary == json!({"busy": false, "text": ""}) && !seen.is_empty() {
            break;
        }
        if let Some(percent) = summary["text"].as_str().and_then(percent) {
            assert_eq!(summary["busy"], true);
            assert!(percent < 100, "{summary}");
            seen.push(percent);
        }
    }
    assert!(seen.len() >= 2, "{seen:?}");
    assert!(seen.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");
    wait_for_log(home, &ready_line(home));
    let status = request(found.port, "GET", "/admin/status", &[&found.bearer()])
        .unwrap()
        .json()
        .unwrap();
    assert_eq!(status["loading_models"], json!([]));
    assert_eq!(status["progress"], json!({"busy": false, "text": ""}));
    finish(setup, gateway);
}

#[test]
fn s18_13_s17_4_s3_15_a_start_up_download_uses_the_gateways_own_token_only_on_hugging_face() {
    let token = "hf_TestTokenForTheFake0123456789";
    let mut config = HfConfig {
        redirect_downloads: true,
        ..HfConfig::default()
    };
    config
        .gated
        .insert(super::tests::REPO.to_owned(), token.to_owned());
    let setup = setup("s18_13_uses_the_gateways_own_token", 2000, &config, "");
    let home = &setup.home;
    let (gateway, _) =
        gateway_conformance::discovery::start_live(home, command(home).env("HF_TOKEN", token))
            .unwrap();
    wait_for_log(home, &ready_line(home));
    assert_eq!(std::fs::read(target(home)).unwrap(), setup.bytes);
    let bearer = format!("Bearer {token}");
    let hf_port = setup.hf.port();
    let requests = record::requests(&hf_root(home)).unwrap();
    assert!(requests.len() >= 3, "{requests:?}");
    for request in &requests {
        let sent = request.header("authorization");
        if request.port == hf_port {
            assert_eq!(sent, Some(bearer.as_str()), "{request:?}");
        } else {
            // The file host is another address: never the token.
            assert_eq!(sent, None, "{request:?}");
        }
    }
    assert_eq!(
        requests_ending(home, &format!("/files/{}/{FILE}", super::tests::REPO)).len(),
        1
    );
    assert!(!log(home).contains(token), "{}", log(home));
    finish(setup, gateway);
}

#[test]
fn s18_13_s2_25_s3_15_the_settings_files_token_wins_over_hf_token_and_is_never_logged() {
    let token = "hf_SettingsFileToken0123456789ab";
    let other = "hf_VariableToken0123456789abcdef";
    let mut config = HfConfig::default();
    config
        .gated
        .insert(super::tests::REPO.to_owned(), token.to_owned());
    let extra = format!("token = \"{token}\"\n");
    let setup = setup(
        "s18_13_the_settings_files_token_wins",
        2000,
        &config,
        &extra,
    );
    let home = &setup.home;
    let (gateway, _) =
        gateway_conformance::discovery::start_live(home, command(home).env("HF_TOKEN", other))
            .unwrap();
    wait_for_log(home, &ready_line(home));
    assert_eq!(std::fs::read(target(home)).unwrap(), setup.bytes);
    let bearer = format!("Bearer {token}");
    let requests = record::requests(&hf_root(home)).unwrap();
    assert!(requests.len() >= 2, "{requests:?}");
    for request in &requests {
        assert_eq!(request.header("authorization"), Some(bearer.as_str()));
    }
    let log = log(home);
    assert!(!log.contains(token), "{log}");
    assert!(!log.contains(other), "{log}");
    finish(setup, gateway);
}
