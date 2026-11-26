//! A model given by an `https` link with a `sha256` pin (S-18.37, C-12.3),
//! checked from outside: an old-style `gateway.toml` in the test's home,
//! the fake Hugging Face standing in for the link's host through the
//! test-only `RUNVIL_GATEWAY_TEST_LINK_ORIGIN` (R-49; the owner's answer,
//! OVERNIGHT-DECISIONS.md 345), so nothing reaches the internet, and the
//! fake llama-server. The file goes to
//! `<models>/.runvil-links/<16 hex>/<file name>` (decision 330).

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, discovery_path, settings_path, start_live};
use gateway_conformance::http::post;
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
use gateway_fakes::hf::{self, HfConfig};
use gateway_fakes::record::{self, RequestRecord};
use gateway_fakes::{FakeServer, sha256_hex};
use serde_json::Value;

use super::tests::{BACKGROUND, command, log, model_bytes, wait_for_log};

/// The model's link; the fake serves its path.
const LINK: &str = "https://models.example/org/repo/resolve/main/linked-Q4.gguf";
/// The link's file name.
const FILE: &str = "linked-Q4.gguf";
/// The model's name.
const NAME: &str = "linked";
/// The test-only stand-in for every link's host (R-49).
const ORIGIN: &str = "RUNVIL_GATEWAY_TEST_LINK_ORIGIN";
/// For a Gateway expected to stop by itself.
const EXIT_TIMEOUT: Duration = Duration::from_secs(30);

/// A test's home, the stand-in server and the file's bytes. The server
/// stops before the home is removed, also when a test fails.
struct Linked {
    server: FakeServer,
    bytes: Vec<u8>,
    home: TestHome,
}

fn server_root(home: &TestHome) -> PathBuf {
    home.root().join("links")
}

/// A home whose settings name the model [`NAME`] by [`LINK`] with the pin
/// `pin` (the file's own when `None`), loaded at start-up when
/// `in_profile`, and the stand-in serving the file.
fn setup(test: &str, pin: Option<&str>, in_profile: bool) -> Linked {
    let home = TestHome::new(test).unwrap();
    let root = server_root(&home);
    let bytes = model_bytes(3000);
    hf::add_file(&root, "org/repo", FILE, &bytes).unwrap();
    hf::write_config(&root, &HfConfig::default()).unwrap();
    let server = FakeServer::start(&fake_exe("fake-hf").unwrap(), &root).unwrap();
    let pin = pin.map_or_else(|| sha256_hex(&bytes), str::to_owned);
    let models = if in_profile {
        format!("\"{NAME}\"")
    } else {
        String::new()
    };
    write_settings(
        &home,
        &format!(
            "[[local_model]]\nname = \"{NAME}\"\nsource = \"{LINK}\"\nsha256 = \"{pin}\"\ncontext = 4096\n\n[[profile]]\nname = \"default\"\nmodels = [{models}]\n"
        ),
    );
    Linked {
        server,
        bytes,
        home,
    }
}

/// Writes an old-style settings file holding `models`, with Hugging Face
/// off this computer, and selects its profile `default`.
fn write_settings(home: &TestHome, models: &str) {
    let settings = settings_path(home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"link-test-key\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n\n{models}"
        ),
    )
    .unwrap();
    gateway_conformance::select_profile(&settings, "default").unwrap();
}

/// A Gateway in `linked`'s home that finds the fake llama-server and the
/// stand-in.
fn launch(linked: &Linked) -> (RunningGateway, Discovery) {
    let home = &linked.home;
    start_live(home, command(home).env(ORIGIN, linked.server.url())).unwrap()
}

/// Where the link's file goes (decision 330).
fn target(home: &TestHome) -> PathBuf {
    let hex = &sha256_hex(LINK.as_bytes())[..16];
    home.home()
        .join(".runvil")
        .join("models")
        .join(".runvil-links")
        .join(hex)
        .join(FILE)
}

fn part(home: &TestHome) -> PathBuf {
    let mut name = target(home).into_os_string();
    name.push(".part");
    PathBuf::from(name)
}

/// The stand-in's requests for the file.
fn fetches(linked: &Linked) -> Vec<RequestRecord> {
    record::requests(&server_root(&linked.home))
        .unwrap()
        .into_iter()
        .filter(|request| request.path().ends_with(&format!("/{FILE}")))
        .collect()
}

/// The fake llama-server's starts so far.
fn starts(home: &TestHome) -> Vec<gateway_fakes::llama::RunRecord> {
    gateway_fakes::llama::runs(&home.root().join("llama-state"))
        .unwrap_or_default()
        .into_iter()
        .filter(|run| run.start.is_some())
        .collect()
}

/// Waits until the fake llama-server has been started `n` times.
fn wait_for_starts(home: &TestHome, n: usize) -> Vec<gateway_fakes::llama::RunRecord> {
    let started = Instant::now();
    loop {
        let runs = starts(home);
        if runs.len() >= n {
            return runs;
        }
        assert!(started.elapsed() < BACKGROUND, "{n} starts:\n{}", log(home));
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn load(found: &Discovery, name: &str) -> (u16, Value) {
    let body = format!("{{\"model\": \"{name}\"}}");
    let answer = post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    (answer.status, answer.json().unwrap_or(Value::Null))
}

fn unload(found: &Discovery, name: &str) {
    let body = format!("{{\"model\": \"{name}\"}}");
    let answer = post(found.port, "/admin/unload-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
}

fn finish(linked: Linked, gateway: RunningGateway) {
    gateway.kill().unwrap();
    linked.server.stop().unwrap();
    linked.home.remove().unwrap();
}

#[test]
fn s18_37_c12_3_a_pinned_link_downloads_and_loads() {
    let linked = setup("s18_37_a_pinned_link_downloads_and_loads", None, true);
    let home = &linked.home;
    let (gateway, found) = launch(&linked);
    let ready = format!(
        "model \"{NAME}\": its file is ready at {}",
        target(home).display()
    );
    wait_for_log(home, &ready);
    assert_eq!(fs::read(target(home)).unwrap(), linked.bytes);
    assert!(!part(home).exists());
    // The model server starts with the checked file.
    let runs = wait_for_starts(home, 1);
    let started = target(home).to_string_lossy().into_owned();
    assert_eq!(runs[0].args.model.as_deref(), Some(started.as_str()));
    // Fetched once, by the link's path, with no Hugging Face token.
    let fetched = fetches(&linked);
    assert_eq!(fetched.len(), 1, "{fetched:?}");
    assert_eq!(fetched[0].path(), format!("/org/repo/resolve/main/{FILE}"));
    assert_eq!(fetched[0].header("authorization"), None);

    // A load route call uses the copy, which still matches its pin.
    unload(&found, NAME);
    let (status, answer) = load(&found, NAME);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(fetches(&linked).len(), 1);
    wait_for_starts(home, 2);

    // A copy that no longer matches is fetched again.
    unload(&found, NAME);
    fs::write(target(home), b"changed on disk").unwrap();
    let (status, answer) = load(&found, NAME);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(fetches(&linked).len(), 2);
    assert_eq!(fs::read(target(home)).unwrap(), linked.bytes);
    assert!(!log(home).contains(" ERROR "), "{}", log(home));
    finish(linked, gateway);
}

#[test]
fn s18_37_s18_5_a_mismatched_pin_fails_the_load_with_502() {
    let pin = "ab".repeat(32);
    let linked = setup("s18_37_a_mismatched_pin_fails_the_load", Some(&pin), false);
    let home = &linked.home;
    let (gateway, found) = launch(&linked);
    let (status, answer) = load(&found, NAME);
    assert_eq!(status, 502, "{answer}");
    assert_eq!(answer["error"]["code"], "model_load_failed");
    assert_eq!(answer["error"]["type"], "server_error");
    assert_eq!(
        answer["error"]["message"],
        format!(
            "model \"{NAME}\": {FILE} failed its checksum (expected sha256 {pin}, got {}); the download was discarded",
            sha256_hex(&linked.bytes)
        )
    );
    // Only the unfinished file the download wrote is gone; not retried.
    assert!(!target(home).exists());
    assert!(!part(home).exists());
    assert_eq!(fetches(&linked).len(), 1);
    assert!(starts(home).is_empty());
    finish(linked, gateway);
}

#[test]
fn s18_37_a_plain_http_link_stops_start_up() {
    let home = TestHome::new("s18_37_a_plain_http_link_stops_start_up").unwrap();
    let pin = "ab".repeat(32);
    write_settings(
        &home,
        &format!(
            "[[local_model]]\nname = \"{NAME}\"\nsource = \"http://127.0.0.1:9/{FILE}\"\nsha256 = \"{pin}\"\n"
        ),
    );
    let finished = GatewayCommand::new(&home).run(EXIT_TIMEOUT).unwrap();
    assert!(!finished.status.success());
    assert!(!discovery_path(&home).exists());
    let line = format!(
        "local_model \"{NAME}\": http://127.0.0.1:9/{FILE} is plain http; only https links with a sha256 pin may be downloaded"
    );
    assert!(log(&home).contains(&line), "{line} not in:\n{}", log(&home));
    home.remove().unwrap();
}

#[test]
fn s18_37_r49_a_test_build_without_the_stand_in_fetches_no_link() {
    let linked = setup("s18_37_a_test_build_without_the_stand_in", None, true);
    let home = &linked.home;
    // No stand-in named: the link's real host is never contacted.
    let (gateway, _) = start_live(home, command(home)).unwrap();
    wait_for_log(
        home,
        &format!(
            "model \"{NAME}\": test builds fetch a link only from the loopback address in {ORIGIN}"
        ),
    );
    assert!(fetches(&linked).is_empty());
    assert!(!target(home).exists());
    finish(linked, gateway);
}

#[test]
fn s18_37_a_path_with_a_pin_is_checked_before_each_load() {
    let home = TestHome::new("s18_37_a_path_with_a_pin_is_checked").unwrap();
    let file = home.root().join("pinned.gguf");
    let bytes = model_bytes(2000);
    fs::write(&file, &bytes).unwrap();
    let written = file.to_string_lossy().replace('\\', "/");
    write_settings(
        &home,
        &format!(
            "[[local_model]]\nname = \"pathed\"\nsource = \"{written}\"\nsha256 = \"{}\"\ncontext = 4096\n\n[[profile]]\nname = \"default\"\nmodels = []\n",
            sha256_hex(&bytes).to_uppercase()
        ),
    );
    let (gateway, found) = start_live(&home, command(&home)).unwrap();
    let (status, answer) = load(&found, "pathed");
    assert_eq!(status, 200, "{answer}");
    // Changed since: the next load is refused before its model server
    // starts, and the file is left as it is.
    unload(&found, "pathed");
    fs::write(&file, b"changed").unwrap();
    let (status, answer) = load(&found, "pathed");
    assert_eq!(status, 502, "{answer}");
    assert_eq!(answer["error"]["code"], "model_load_failed");
    assert_eq!(
        answer["error"]["message"],
        format!("model \"pathed\": {written} does not match its sha256 pin")
    );
    assert_eq!(starts(&home).len(), 1);
    assert_eq!(fs::read(&file).unwrap(), b"changed");
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s18_37_s23_3_c12_3_pins_with_spaces_around_them_are_accepted() {
    // D-144: the existing format allows spaces around a pin (and any
    // letter case); old files keep loading, and the trimmed pin is what
    // the file is checked against.
    let linked = setup("s18_37_pins_with_spaces", None, true);
    let home = &linked.home;
    let pin = format!("  {}  ", sha256_hex(&linked.bytes).to_uppercase());
    let file = home.root().join("pinned.gguf");
    let bytes = model_bytes(2000);
    fs::write(&file, &bytes).unwrap();
    let written = file.to_string_lossy().replace('\\', "/");
    let speech_pin = format!(" {} ", "ab".repeat(32));
    write_settings(
        home,
        &format!(
            "[[local_model]]\nname = \"{NAME}\"\nsource = \"{LINK}\"\nsha256 = \"{pin}\"\ncontext = 4096\n\n\
             [[local_model]]\nname = \"pathed\"\nsource = \"{written}\"\nsha256 = \"\t{}  \"\ncontext = 4096\n\n\
             [[stt_model]]\nname = \"speech\"\nrole = \"interim\"\nsource = \"https://models.example/s.bin\"\nsha256 = \"{speech_pin}\"\n\n\
             [[profile]]\nname = \"default\"\nmodels = [\"{NAME}\"]\n",
            sha256_hex(&bytes)
        ),
    );
    let (gateway, found) = launch(&linked);
    let ready = format!(
        "model \"{NAME}\": its file is ready at {}",
        target(home).display()
    );
    wait_for_log(home, &ready);
    assert_eq!(fs::read(target(home)).unwrap(), linked.bytes);
    wait_for_starts(home, 1);
    // A file on this computer with a padded pin is checked and loads.
    unload(&found, NAME);
    let (status, answer) = load(&found, "pathed");
    assert_eq!(status, 200, "{answer}");
    wait_for_starts(home, 2);
    assert!(!log(home).contains(" ERROR "), "{}", log(home));
    finish(linked, gateway);
}
