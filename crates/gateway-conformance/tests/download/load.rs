//! A load route call for a model whose files are not on the computer
//! downloads them first (S-10.5, S-18), with the Gateway's own Hugging Face
//! token only for the sign-in cookie, never for the key (S-3.8, S-18.13).

use std::fs;

use gateway_conformance::discovery::settings_path;
use gateway_conformance::http::{post, request};
use gateway_fakes::hf::HfConfig;
use gateway_fakes::record::{self, RequestRecord};
use serde_json::json;

use super::tests::{MODEL, assert_downloaded, finish, hf_root, launch, setup, target};

/// The fake Hugging Face's requests so far.
fn hf_requests(home: &gateway_conformance::TestHome) -> Vec<RequestRecord> {
    record::requests(&hf_root(home)).unwrap()
}

#[test]
fn s10_5_s3_8_s18_13_a_load_downloads_missing_files_with_the_owners_token_only_for_the_cookie() {
    let setup = setup(
        "a_load_downloads",
        4096,
        &HfConfig::default(),
        "token = \"owners-hf-token\"\n",
    );
    let home = &setup.home;
    // The profile loads nothing at start.
    let settings = settings_path(home);
    let text = fs::read_to_string(&settings).unwrap();
    let text = text.replace(&format!("models = [\"{MODEL}\"]"), "models = []");
    fs::write(&settings, text).unwrap();
    let (gateway, found) = launch(home);
    assert!(hf_requests(home).is_empty());

    let body = format!("{{\"model\": \"{MODEL}\"}}");
    let answer = post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap(),
        json!({
            "status": "loaded", "model": MODEL, "evicted": [],
            "context": 16384, "max_context": null, "memory_warning": null,
            "fit_retries": [], "cpu_fallback": null,
        })
    );
    assert_downloaded(home, &setup.bytes);
    let by_key = hf_requests(home);
    assert!(!by_key.is_empty());
    for asked in &by_key {
        assert_eq!(asked.header("authorization"), None, "{}", asked.path());
    }

    // Again with the sign-in cookie, the file gone: the owner's token.
    let unloaded = post(found.port, "/admin/unload-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(unloaded.status, 200);
    fs::remove_file(target(home)).unwrap();
    let auth = request(
        found.port,
        "GET",
        &format!("/auth?key={}", found.api_key),
        &[],
    )
    .unwrap();
    let cookie = format!(
        "Cookie: {}",
        auth.header("set-cookie")
            .unwrap()
            .split(';')
            .next()
            .unwrap()
    );
    let answer = post(
        found.port,
        "/admin/load-model",
        &[&cookie, "Sec-Fetch-Site: same-origin"],
        &body,
    )
    .unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_downloaded(home, &setup.bytes);
    let by_cookie: Vec<RequestRecord> = hf_requests(home).into_iter().skip(by_key.len()).collect();
    assert!(!by_cookie.is_empty());
    for asked in &by_cookie {
        assert_eq!(
            asked.header("authorization"),
            Some("Bearer owners-hf-token"),
            "{}",
            asked.path()
        );
    }
    finish(setup, gateway);
}
