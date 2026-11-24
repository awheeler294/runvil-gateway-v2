//! Milestone 14.10: a token Hugging Face refuses (expired or revoked) is
//! dropped and the read sent again without it (S-17.6), in a load, a
//! download from the download routes and a version list; what a load or
//! download then shows (S-17.7, S-18.14). The Gateway's own token is
//! `[hf] token`, used for the sign-in cookie (S-3.8); the fake Hugging Face
//! refuses it everywhere.

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::http::{post, request};
use gateway_fakes::hf::{self, HfConfig};
use gateway_fakes::record::{self, RequestRecord};
use gateway_fakes::rule::Rule;
use serde_json::Value;

use super::tests::{BACKGROUND, MODEL, REPO, finish, hf_root, launch, log, setup};

/// The Gateway's own token, which Hugging Face no longer accepts.
const REFUSED: &str = "hf_expired_token_0010";
const LOCKED: &str = "acme/Locked-GGUF:Q4_K_M";
const LOCKED_REPO: &str = "acme/Locked-GGUF";
/// S-17.7's notice at the end of a load's `memory_warning`.
const NOTICE: &str = "Hugging Face rejected the saved token (it may be expired or revoked), so this public model was read without it. Update or clear the token in Settings to keep access to gated and private models.";
const WARNING: &str = "Hugging Face refused the credential (401); read anonymously instead. Update or clear the Hugging Face token.";
const DOWNLOADING: &str = "Hugging Face rejected the saved token (HTTP 401); downloading without it. Update or remove the token in Settings if it has expired or been revoked.";

/// A fake Hugging Face that refuses [`REFUSED`] and serves [`MODEL`] and
/// [`LOCKED_REPO`] (gated, open to another token only), with `rules`; the
/// settings give [`REFUSED`] as `[hf] token`, name both models and load
/// none at start-up.
fn refused_setup(name: &str, rules: Vec<Rule>) -> super::tests::Setup {
    let mut config = HfConfig {
        refused_tokens: vec![REFUSED.to_owned()],
        rules,
        ..HfConfig::default()
    };
    config
        .gated
        .insert(LOCKED_REPO.to_owned(), "hf_someone_else".to_owned());
    let setup = setup(name, 4_000, &config, &format!("token = \"{REFUSED}\"\n"));
    let root = hf_root(&setup.home);
    hf::add_file(&root, LOCKED_REPO, "Locked-Q4_K_M.gguf", &[4; 64]).unwrap();
    let settings = settings_path(&setup.home);
    let text = fs::read_to_string(&settings).unwrap();
    let text = text.replace(
        &format!("models = [\"{MODEL}\"]"),
        &format!(
            "models = []\n\n[[local_model]]\nname = \"{LOCKED}\"\nsource = \"{LOCKED}\"\ncontext = 4096\n"
        ),
    );
    fs::write(&settings, text).unwrap();
    setup
}

/// The sign-in cookie and the page's own `Sec-Fetch-Site`.
fn page(found: &Discovery) -> [String; 2] {
    let path = format!("/auth?key={}", found.api_key);
    let auth = request(found.port, "GET", &path, &[]).unwrap();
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

fn carries_refused(asked: &RequestRecord) -> bool {
    asked.header("authorization") == Some(format!("Bearer {REFUSED}").as_str())
}

/// The first request carried the refused token and every later one went
/// without any.
fn first_only_with_the_token(asked: &[RequestRecord]) {
    assert!(asked.len() >= 2, "{}", asked.len());
    assert!(carries_refused(&asked[0]), "{}", asked[0].path());
    for later in &asked[1..] {
        assert_eq!(later.header("authorization"), None, "{}", later.path());
    }
}

/// The log holds `text` exactly `times` times, and never the token.
fn logged(home: &gateway_conformance::TestHome, text: &str, times: usize) {
    let log = log(home);
    assert_eq!(log.matches(text).count(), times, "{text}\n{log}");
    assert!(!log.contains(REFUSED), "{log}");
}

#[test]
fn s17_6_s17_7_a_load_reads_a_public_model_without_a_refused_token() {
    let setup = refused_setup("s17_6_load_reads_without_a_refused_token", Vec::new());
    let home = &setup.home;
    let (gateway, found) = launch(home);
    let [cookie, site] = page(&found);
    let body = format!("{{\"model\": \"{MODEL}\"}}");
    let answer = post(found.port, "/admin/load-model", &[&cookie, &site], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    let warning = answer.json().unwrap()["memory_warning"].clone();
    assert!(
        warning.as_str().is_some_and(|text| text.ends_with(NOTICE)),
        "{warning}"
    );
    let asked = asked(home, REPO);
    first_only_with_the_token(&asked);
    assert!(asked.iter().any(|one| one.path().contains("/resolve/")));
    logged(home, WARNING, 1);
    finish(setup, gateway);
}

#[test]
fn s17_7_a_gated_model_and_a_refused_token_is_hf_token_rejected() {
    let setup = refused_setup("s17_7_gated_model_and_a_refused_token", Vec::new());
    let home = &setup.home;
    let (gateway, found) = launch(home);
    let [cookie, site] = page(&found);
    let body = format!("{{\"model\": \"{LOCKED}\"}}");
    let answer = post(found.port, "/admin/load-model", &[&cookie, &site], &body).unwrap();
    assert_eq!(answer.status, 400, "{}", answer.text());
    let error = answer.json().unwrap()["error"].clone();
    assert_eq!(error["type"], "invalid_request_error");
    assert_eq!(error["code"], "hf_token_rejected");
    assert_eq!(
        error["message"],
        "Hugging Face rejected the saved token (HTTP 401); it may be expired or revoked. Update or clear it in Settings, then try again."
    );
    // The list, read with the token then once without; nothing else.
    let asked = asked(home, LOCKED_REPO);
    assert_eq!(asked.len(), 2, "{asked:?}");
    first_only_with_the_token(&asked);
    logged(
        home,
        "Load of acme/Locked-GGUF:Q4_K_M failed: Hugging Face rejected the token",
        1,
    );
    logged(
        home,
        "Hugging Face refused the credential (401); the anonymous retry failed too: HTTP 401",
        1,
    );
    let folder = home.home().join(".runvil").join("models").join("acme");
    assert!(
        !folder
            .join("Locked-GGUF")
            .join("Locked-Q4_K_M.gguf")
            .exists()
    );
    finish(setup, gateway);
}

#[test]
fn s18_14_a_download_with_a_refused_token_never_sends_it_again() {
    let setup = refused_setup("s18_14_download_never_sends_it_again", Vec::new());
    let home = &setup.home;
    let (gateway, found) = launch(home);
    let [cookie, site] = page(&found);
    let body = format!("{{\"source\": \"{MODEL}\"}}");
    let answer = post(found.port, "/admin/downloads", &[&cookie, &site], &body).unwrap();
    assert_eq!(answer.status, 202, "{}", answer.text());
    let started = Instant::now();
    let row: Value = loop {
        let rows = request(found.port, "GET", "/admin/downloads", &[&found.bearer()])
            .unwrap()
            .json()
            .unwrap();
        let row = rows["downloads"][0].clone();
        if row["status"] != "running" {
            break row;
        }
        assert!(started.elapsed() < BACKGROUND, "{rows}");
        std::thread::sleep(Duration::from_millis(50));
    };
    // It finishes as usual, and its row shows nothing more (S-17.7).
    assert_eq!(row["status"], "done", "{row}");
    assert_eq!(row["error"], Value::Null, "{row}");
    let asked = asked(home, REPO);
    first_only_with_the_token(&asked);
    assert!(asked.iter().any(|one| one.path().contains("/resolve/")));
    logged(home, WARNING, 1);
    logged(home, DOWNLOADING, 1);
    finish(setup, gateway);
}

#[test]
fn s17_6_a_version_list_reads_without_a_refused_token() {
    let setup = refused_setup("s17_6_version_list_reads_without", Vec::new());
    let home = &setup.home;
    let (gateway, found) = launch(home);
    let token = format!("X-Runvil-HF-Token: {REFUSED}");
    let path = format!("/admin/hf/model/{REPO}/versions");
    let answer = request(found.port, "GET", &path, &[&found.bearer(), &token]).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(
        !answer.json().unwrap()["versions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let asked = asked(home, REPO);
    assert_eq!(asked.len(), 2);
    first_only_with_the_token(&asked);
    finish(setup, gateway);
}

#[test]
fn s17_6_another_refusal_is_not_read_again() {
    let tree = format!("/api/models/{REPO}/tree");
    let setup = refused_setup(
        "s17_6_another_refusal_is_not_read_again",
        vec![Rule::new(&tree, 403, "{\"error\": \"no\"}")],
    );
    let home = &setup.home;
    let (gateway, found) = launch(home);
    let token = format!("X-Runvil-HF-Token: {REFUSED}");
    let path = format!("/admin/hf/model/{REPO}/versions");
    let answer = request(found.port, "GET", &path, &[&found.bearer(), &token]).unwrap();
    assert_eq!(answer.status, 403, "{}", answer.text());
    let asked = asked(home, REPO);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(carries_refused(&asked[0]));
    finish(setup, gateway);
}
