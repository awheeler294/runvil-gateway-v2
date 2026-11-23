//! Milestone 14.7 review: a Hugging Face token saved and applied while the
//! Gateway runs is used from the next request to Hugging Face (S-2.25) by
//! every download: a start-up model still waiting its turn, a load route
//! call and the download route, each with the sign-in cookie only (S-3.8,
//! S-18.13). The token is staged and applied through `/admin/hf/token`
//! (S-17.8) with the key.

use std::fmt::Write as _;
use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::http::{RawResponse, exchange, post, request};
use gateway_fakes::hf::{self, FileOptions, HfConfig};
use gateway_fakes::record::{self, RequestRecord};

use super::tests::{BACKGROUND, FILE, MODEL, REPO, finish, hf_root, launch, setup};

const LOCKED: &str = "acme/Locked-GGUF:Q4_K_M";
const LOCKED_REPO: &str = "acme/Locked-GGUF";
const OWNER: &str = "hf_owner_token_applied_0006";
/// The file in the fake's folder that lets [`MODEL`]'s download go on.
const GATE: &str = "model-download-gate";

/// `method path` with the key and, when given, a JSON `body`.
fn send(found: &Discovery, method: &str, path: &str, body: Option<&str>) -> RawResponse {
    let port = found.port;
    let mut text = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\n",
        found.bearer()
    );
    match body {
        Some(body) => write!(
            text,
            "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap(),
        None => text.push_str("Content-Length: 0\r\n\r\n"),
    }
    exchange(port, &text).unwrap()
}

/// The settings' revision now (E-1.1).
fn revision(found: &Discovery) -> String {
    let answer = send(found, "GET", "/admin/config-dirty", None);
    answer.json().unwrap()["revision"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Stages [`OWNER`] through `PUT /admin/hf/token`, then applies it.
fn save_and_apply(found: &Discovery) {
    let path = format!("/admin/hf/token?revision={}", revision(found));
    let body = format!("{{\"token\": \"{OWNER}\"}}");
    let staged = send(found, "PUT", &path, Some(&body));
    assert_eq!(staged.status, 200, "{}", staged.text());
    let path = format!("/admin/config-apply?revision={}", revision(found));
    let applied = send(found, "POST", &path, None);
    assert_eq!(applied.status, 200, "{}", applied.text());
}

/// The sign-in cookie and the page's own `Sec-Fetch-Site`.
fn page(found: &Discovery) -> [String; 2] {
    let auth = request(
        found.port,
        "GET",
        &format!("/auth?key={}", found.api_key),
        &[],
    )
    .unwrap();
    let cookie = auth
        .header("set-cookie")
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    [
        format!("Cookie: {cookie}"),
        "Sec-Fetch-Site: same-origin".to_owned(),
    ]
}

/// The fake Hugging Face's requests whose path holds `part`.
fn asked(home: &gateway_conformance::TestHome, part: &str) -> Vec<RequestRecord> {
    record::requests(&hf_root(home))
        .unwrap()
        .into_iter()
        .filter(|asked| asked.path().contains(part))
        .collect()
}

/// Waits until the fake Hugging Face was asked for a path holding `part`;
/// those requests.
fn wait_for_asked(home: &gateway_conformance::TestHome, part: &str) -> Vec<RequestRecord> {
    let started = Instant::now();
    loop {
        let found = asked(home, part);
        if !found.is_empty() {
            return found;
        }
        assert!(started.elapsed() < BACKGROUND, "nothing asked for {part}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Checks every request in `asked` carried [`OWNER`].
fn all_carry_owner(asked: &[RequestRecord]) {
    let bearer = format!("Bearer {OWNER}");
    assert!(!asked.is_empty());
    for one in asked {
        assert_eq!(
            one.header("authorization"),
            Some(bearer.as_str()),
            "{}",
            one.path()
        );
    }
}

/// A fake Hugging Face serving [`MODEL`] and the gated [`LOCKED_REPO`]
/// (open to [`OWNER`] only); with `held`, [`MODEL`]'s download is held
/// until the test writes [`GATE`] in the fake's folder. The settings give
/// no token and name both models, the profile loading `profile`; the test
/// is `name`.
fn gated_setup(name: &str, held: bool, profile: &str) -> super::tests::Setup {
    let mut config = HfConfig::default();
    if held {
        config.files.insert(
            format!("{REPO}/{FILE}"),
            FileOptions {
                wait_for: Some(GATE.to_owned()),
                ..FileOptions::default()
            },
        );
    }
    config
        .gated
        .insert(LOCKED_REPO.to_owned(), OWNER.to_owned());
    let setup = setup(name, 200_000, &config, "");
    let root = hf_root(&setup.home);
    hf::add_file(&root, LOCKED_REPO, "Locked-Q4_K_M.gguf", &[4; 64]).unwrap();
    hf::add_file(&root, LOCKED_REPO, "Locked-Q8_0.gguf", &[5; 64]).unwrap();
    let settings = settings_path(&setup.home);
    let text = fs::read_to_string(&settings).unwrap();
    let models = format!("models = [\"{MODEL}\"]");
    let text = text.replace(
        &models,
        &format!(
            "models = [{profile}]\n\n[[local_model]]\nname = \"{LOCKED}\"\nsource = \"{LOCKED}\"\ncontext = 4096\n"
        ),
    );
    fs::write(&settings, text).unwrap();
    setup
}

#[test]
fn s2_25_s18_13_a_start_up_model_waiting_its_turn_uses_the_token_applied_meanwhile() {
    // The first model's download is held until the token is applied; the
    // gated one waits its turn.
    let setup = gated_setup(
        "s2_25_start_up_model_uses_the_applied_token",
        true,
        &format!("\"{MODEL}\", \"{LOCKED}\""),
    );
    let home = &setup.home;
    let (gateway, found) = launch(home);
    wait_for_asked(home, FILE);
    save_and_apply(&found);
    assert!(
        asked(home, LOCKED_REPO).is_empty(),
        "the gated model began before the apply"
    );
    fs::write(hf_root(home).join(GATE), b"open").unwrap();
    let first = wait_for_asked(home, LOCKED_REPO);
    all_carry_owner(&first);
    finish(setup, gateway);
}

#[test]
fn s2_25_s18_13_a_load_and_the_download_route_use_the_token_applied_for_the_cookie() {
    let setup = gated_setup("s2_25_load_and_downloads_use_the_applied_token", false, "");
    let home = &setup.home;
    let (gateway, found) = launch(home);
    save_and_apply(&found);
    let [cookie, site] = page(&found);
    let body = format!("{{\"model\": \"{LOCKED}\"}}");
    let answer = post(found.port, "/admin/load-model", &[&cookie, &site], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    all_carry_owner(&asked(home, LOCKED_REPO));

    let before = asked(home, LOCKED_REPO).len();
    let body = format!("{{\"source\": \"{LOCKED_REPO}:Q8_0\"}}");
    let answer = post(found.port, "/admin/downloads", &[&cookie, &site], &body).unwrap();
    assert_eq!(answer.status, 202, "{}", answer.text());
    let started = Instant::now();
    loop {
        let rows = request(found.port, "GET", "/admin/downloads", &[&found.bearer()])
            .unwrap()
            .json()
            .unwrap();
        let state = rows["downloads"][0]["status"].clone();
        if state != "running" {
            assert_eq!(state, "done", "{rows}");
            break;
        }
        assert!(started.elapsed() < BACKGROUND, "{rows}");
        std::thread::sleep(Duration::from_millis(50));
    }
    let by_route = asked(home, LOCKED_REPO).split_off(before);
    assert!(
        by_route
            .iter()
            .any(|one| one.path().ends_with("Locked-Q8_0.gguf"))
    );
    all_carry_owner(&by_route);
    finish(setup, gateway);
}
