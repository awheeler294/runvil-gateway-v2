//! Milestone 14.11: the load route's own Hugging Face token header (S-10.30,
//! S-18.13): a caller's `X-Runvil-HF-Token` is used for the download its
//! load makes, in place of the Gateway's own (the cookie) or none (the key),
//! never logged or answered, and sent only to Hugging Face's own address
//! (S-17.4); a refused one goes through S-17.6; a refusal of access ends
//! with S-18.4's advice for a caller's own token; a bad header is S-17.5's
//! 400 before anything starts.

use std::fmt::Write as _;
use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::http::{RawResponse, post, request};
use gateway_fakes::hf::{self, HfConfig};
use gateway_fakes::record::{self, RequestRecord};
use gateway_fakes::rule::Rule;
use serde_json::Value;

use super::tests::{BACKGROUND, FILE, MODEL, REPO, finish, hf_root, launch, log, setup};

/// The Gateway's own token (`[hf] token`), which the gated repo refuses.
const OWN: &str = "hf_gateway_own_token_0011";
/// The caller's own token, the one the gated repo accepts.
const CALLER: &str = "hf_caller_own_token_0011";
/// A caller's token Hugging Face no longer accepts.
const EXPIRED: &str = "hf_caller_expired_token_0011";
const LOCKED: &str = "acme/Locked-GGUF:Q4_K_M";
const LOCKED8: &str = "acme/Locked-GGUF:Q8_0";
const LOCKED_REPO: &str = "acme/Locked-GGUF";
/// S-18.4's advice for a download made with a caller's own token.
const HEADER_ADVICE: &str = "If it is gated or private, accept its license on huggingface.co and send a Hugging Face access token in the X-Runvil-HF-Token header.";
/// S-17.3's own advice.
const SETTINGS_ADVICE: &str = "If it is gated or private, accept its license on huggingface.co and save a Hugging Face token in Settings or set HF_TOKEN.";
/// S-17.7's notice at the end of a load's `memory_warning`.
const NOTICE: &str = "Hugging Face rejected the saved token (it may be expired or revoked), so this public model was read without it. Update or clear the token in Settings to keep access to gated and private models.";

/// A fake Hugging Face serving [`MODEL`] and [`LOCKED_REPO`] (gated, open to
/// [`CALLER`] only), refusing [`EXPIRED`] and sending downloads on to its
/// file host; the settings give [`OWN`] as `[hf] token`, name [`LOCKED`]
/// and [`LOCKED8`] too and load nothing at start-up.
fn token_setup(name: &str) -> super::tests::Setup {
    token_setup_with(name, Vec::new())
}

/// [`token_setup`], the fake also answering by `rules` first.
fn token_setup_with(name: &str, rules: Vec<Rule>) -> super::tests::Setup {
    let mut config = HfConfig {
        refused_tokens: vec![EXPIRED.to_owned()],
        rules,
        redirect_downloads: true,
        ..HfConfig::default()
    };
    config
        .gated
        .insert(LOCKED_REPO.to_owned(), CALLER.to_owned());
    let setup = setup(name, 4_000, &config, &format!("token = \"{OWN}\"\n"));
    let root = hf_root(&setup.home);
    hf::add_file(&root, LOCKED_REPO, "Locked-Q4_K_M.gguf", &[4; 64]).unwrap();
    hf::add_file(&root, LOCKED_REPO, "Locked-Q8_0.gguf", &[5; 64]).unwrap();
    let settings = settings_path(&setup.home);
    let text = fs::read_to_string(&settings).unwrap();
    let mut entries = String::new();
    for model in [LOCKED, LOCKED8] {
        write!(
            entries,
            "\n[[local_model]]\nname = \"{model}\"\nsource = \"{model}\"\ncontext = 4096\n"
        )
        .unwrap();
    }
    let text = text.replace(
        &format!("models = [\"{MODEL}\"]"),
        &format!("models = []\n{entries}"),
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

/// `POST /admin/load-model` for `model` with `credentials` and `token` in
/// the header.
fn load(found: &Discovery, credentials: &[&str], model: &str, token: &str) -> RawResponse {
    let header = format!("X-Runvil-HF-Token: {token}");
    let mut headers = credentials.to_vec();
    headers.push(&header);
    let body = format!("{{\"model\": \"{model}\"}}");
    post(found.port, "/admin/load-model", &headers, &body).unwrap()
}

/// The fake's requests whose path holds `part`.
fn asked(home: &gateway_conformance::TestHome, part: &str) -> Vec<RequestRecord> {
    record::requests(&hf_root(home))
        .unwrap()
        .into_iter()
        .filter(|asked| asked.path().contains(part))
        .collect()
}

/// Every request to Hugging Face itself in `asked` carried `token`, and
/// none to its file host carried any.
fn carried(asked: &[RequestRecord], token: &str) {
    let bearer = format!("Bearer {token}");
    assert!(asked.iter().any(|one| one.path().starts_with("/files/")));
    for one in asked {
        let expected = (!one.path().starts_with("/files/")).then_some(bearer.as_str());
        assert_eq!(one.header("authorization"), expected, "{}", one.path());
    }
}

fn error_message(answer: &RawResponse) -> String {
    answer.json().unwrap()["error"]["message"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn s10_30_s18_13_the_load_route_downloads_with_the_caller_s_header() {
    let setup = token_setup("s10_30_load_route_uses_the_caller_s_header");
    let home = &setup.home;
    let (gateway, found) = launch(home);
    // The key, which would have no token: the caller's is used.
    let answer = load(&found, &[&found.bearer()], LOCKED, &format!("  {CALLER}  "));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!answer.text().contains(CALLER));
    carried(&asked(home, LOCKED_REPO), CALLER);
    // The cookie, which would have the Gateway's own: the caller's wins.
    let before = asked(home, LOCKED_REPO).len();
    let [cookie, site] = page(&found);
    let answer = load(&found, &[&cookie, &site], LOCKED8, CALLER);
    assert_eq!(answer.status, 200, "{}", answer.text());
    carried(&asked(home, LOCKED_REPO).split_off(before), CALLER);
    // A load whose files are on the computer ignores the header: unloaded
    // first, so the load starts it from its files.
    let body = format!("{{\"model\": \"{LOCKED}\"}}");
    let unloaded = post(found.port, "/admin/unload-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(unloaded.status, 200, "{}", unloaded.text());
    let before = asked(home, LOCKED_REPO).len();
    let answer = load(&found, &[&found.bearer()], LOCKED, "hf_ignored_token");
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(asked(home, LOCKED_REPO).len(), before);
    // Never logged, never kept in the settings.
    let log = log(home);
    assert!(!log.contains(CALLER), "{log}");
    let settings = fs::read_to_string(settings_path(home)).unwrap();
    assert!(!settings.contains(CALLER), "{settings}");
    finish(setup, gateway);
}

#[test]
fn s10_30_s18_4_a_refusal_of_a_caller_s_own_token_advises_the_header() {
    let setup = token_setup("s18_4_refusal_advises_the_header");
    let home = &setup.home;
    let (gateway, found) = launch(home);
    let key = found.bearer();
    // A caller's token the gated repo refuses (403): the header's advice.
    let answer = load(&found, &[&key], LOCKED, "hf_not_on_the_list");
    assert_eq!(answer.status, 502, "{}", answer.text());
    let expected = format!("Hugging Face refused access to {LOCKED_REPO} (403). {HEADER_ADVICE}");
    let message = error_message(&answer);
    assert!(message.ends_with(&expected), "{message}");
    // No token (the key, no header): S-17.3's own advice.
    let body = format!("{{\"model\": \"{LOCKED}\"}}");
    let answer = post(found.port, "/admin/load-model", &[&key], &body).unwrap();
    assert_eq!(answer.status, 502, "{}", answer.text());
    let expected = format!("Hugging Face refused access to {LOCKED_REPO} (401). {SETTINGS_ADVICE}");
    let message = error_message(&answer);
    assert!(message.ends_with(&expected), "{message}");
    // The download route, with a caller's own token: the header's advice.
    let header = "X-Runvil-HF-Token: hf_not_on_the_list";
    let body = format!("{{\"source\": \"{LOCKED8}\"}}");
    let answer = post(found.port, "/admin/downloads", &[&key, header], &body).unwrap();
    assert_eq!(answer.status, 202, "{}", answer.text());
    let started = Instant::now();
    let row = loop {
        let rows: Value = request(found.port, "GET", "/admin/downloads", &[&key])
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
    assert_eq!(row["status"], "failed", "{row}");
    let expected = format!("Hugging Face refused access to {LOCKED_REPO} (403). {HEADER_ADVICE}");
    assert!(
        row["error"]
            .as_str()
            .is_some_and(|text| text.ends_with(&expected)),
        "{row}"
    );
    finish(setup, gateway);
}

#[test]
fn s10_30_s3_8_a_bad_header_is_refused_before_anything_starts() {
    let setup = token_setup("s10_30_bad_header_refused");
    let home = &setup.home;
    let (gateway, found) = launch(home);
    let answer = load(&found, &[&found.bearer()], LOCKED, &"t".repeat(513));
    assert_eq!(answer.status, 400, "{}", answer.text());
    let error = answer.json().unwrap()["error"].clone();
    assert_eq!(error["code"], "malformed_request", "{error}");
    assert_eq!(
        error["message"],
        "The X-Runvil-HF-Token header must be text of at most 512 characters."
    );
    // Checked before the body too.
    let header = format!("X-Runvil-HF-Token: {}", "t".repeat(513));
    let answer = post(
        found.port,
        "/admin/load-model",
        &[&found.bearer(), &header],
        "{",
    )
    .unwrap();
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert_eq!(
        error_message(&answer),
        "The X-Runvil-HF-Token header must be text of at most 512 characters."
    );
    assert!(asked(home, LOCKED_REPO).is_empty());
    // At most 512 characters is used.
    let longest = format!("{CALLER}{}", "x".repeat(512 - CALLER.len()));
    let answer = load(&found, &[&found.bearer()], LOCKED, &longest);
    assert_eq!(answer.status, 502, "{}", answer.text());
    let first = asked(home, LOCKED_REPO);
    let bearer = format!("Bearer {longest}");
    assert_eq!(first[0].header("authorization"), Some(bearer.as_str()));
    finish(setup, gateway);
}

#[test]
fn s10_30_s17_6_s17_7_a_refused_caller_s_token_is_read_without() {
    let setup = token_setup("s10_30_refused_caller_token_read_without");
    let home = &setup.home;
    let (gateway, found) = launch(home);
    // A public model: read without it, with S-17.7's notice.
    let answer = load(&found, &[&found.bearer()], MODEL, EXPIRED);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let warning = answer.json().unwrap()["memory_warning"].clone();
    assert!(
        warning.as_str().is_some_and(|text| text.ends_with(NOTICE)),
        "{warning}"
    );
    let asked_public = asked(home, REPO);
    let bearer = format!("Bearer {EXPIRED}");
    assert_eq!(
        asked_public[0].header("authorization"),
        Some(bearer.as_str())
    );
    // The gated one fails too: S-17.7's refusal.
    let answer = load(&found, &[&found.bearer()], LOCKED, EXPIRED);
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["error"]["code"], "hf_token_rejected");
    let log = log(home);
    assert!(!log.contains(EXPIRED), "{log}");
    finish(setup, gateway);
}

#[test]
fn s18_4_s10_30_a_file_refused_to_a_caller_s_own_token_advises_the_header() {
    // The list is read; the file itself is refused (403).
    let refuse = Rule::new(&format!("/{REPO}/resolve/main/{FILE}"), 403, "refused");
    let setup = token_setup_with("s18_4_file_refused_advises_the_header", vec![refuse]);
    let home = &setup.home;
    let (gateway, found) = launch(home);
    let answer = load(&found, &[&found.bearer()], MODEL, CALLER);
    assert_eq!(answer.status, 502, "{}", answer.text());
    let expected = format!("Hugging Face refused access to {REPO} (403). {HEADER_ADVICE}");
    let message = error_message(&answer);
    assert!(message.ends_with(&expected), "{message}");
    assert!(
        asked(home, REPO)
            .iter()
            .any(|one| one.path().ends_with("/tree/main"))
    );
    finish(setup, gateway);
}
