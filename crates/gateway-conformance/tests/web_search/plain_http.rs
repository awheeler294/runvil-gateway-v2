//! A web search `base_url` with plain `http://` is refused unless it is on
//! this computer (decision 512 item 9; milestone 16.38), so the search
//! provider's key never travels unencrypted: at start-up and in a staged
//! edit. The fake on `http://127.0.0.1` still works (every other test of
//! `web_search` uses it).

use std::fs;
use std::time::Duration;

use gateway_conformance::discovery::{log_path, settings_path};
use gateway_conformance::{GatewayCommand, NO_HF, TestHome};
use serde_json::json;

use super::setup::{KEY, SEARCH_KEY, Setup, refusal};

/// The message for a plain `http://` address off this computer.
const MESSAGE: &str = "tools.web_search.base_url must be an https:// address unless it is on this computer (localhost, 127.x.x.x or ::1), so the key is never sent unencrypted";

#[test]
fn s23_8_a_plain_http_base_url_off_this_computer_stops_the_start() {
    let home = TestHome::new("s23_8_plain_http_stops_the_start").unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"{KEY}\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n\n[tools.web_search]\nprovider = \"brave\"\n\
             base_url = \"http://search.example/res/v1\"\napi_key = \"{SEARCH_KEY}\"\n"
        ),
    )
    .unwrap();
    let finished = GatewayCommand::new(&home)
        .run(Duration::from_secs(30))
        .unwrap();
    assert!(!finished.status.success());
    let log = fs::read_to_string(log_path(&home)).unwrap();
    assert!(log.contains(MESSAGE), "{log}");
    assert!(!log.contains(SEARCH_KEY), "{log}");
    home.remove().unwrap();
}

#[test]
fn s23_8_a_staged_plain_http_base_url_off_this_computer_is_refused() {
    let setup = Setup::new("s23_8_plain_http_staged", Vec::new(), "");
    for address in [
        "http://search.example/res/v1",
        "http://192.168.1.2/res/v1",
        "http://128.0.0.1/res/v1",
        "http://localhost.example/res/v1",
    ] {
        let path = setup.revised("/admin/settings/tools.web_search");
        let body = json!({"provider": "brave", "base_url": address, "api_key": SEARCH_KEY});
        let answer = setup.send("PUT", &path, Some(&body));
        let (status, _, _, message) = refusal(&answer);
        assert_eq!(status, 422, "{address}: {}", answer.text());
        assert!(message.contains(MESSAGE), "{address}: {message}");
        assert!(!answer.text().contains(SEARCH_KEY));
    }
    // On this computer, or https: staged.
    for address in [
        "http://localhost:9/res/v1",
        "http://127.0.0.2:9/res/v1",
        "http://[::1]:9/res/v1",
        "https://search.example/res/v1",
    ] {
        let path = setup.revised("/admin/settings/tools.web_search");
        let body = json!({"provider": "brave", "base_url": address});
        let answer = setup.send("PUT", &path, Some(&body));
        assert_eq!(answer.status, 200, "{address}: {}", answer.text());
    }
    setup.finish();
}
