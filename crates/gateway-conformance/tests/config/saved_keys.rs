//! Part 26a: the Gateway's own key when `gateway.toml` has none (S-2.15),
//! saved encrypted in `gateway.secrets.toml` with its key in `secret.key`
//! (S-2.13), and saved keys that cannot be read (S-2.14), seen from
//! outside: the settings file, the discovery file, the log and the files
//! in the test's own home.

use std::fs;
use std::path::{Path, PathBuf};

use gateway_conformance::discovery::{
    LOCK_RELEASE_TIMEOUT, discovery_path, lock_file_within, log_path, run_dir, settings_path,
    start_live,
};
use gateway_conformance::{GatewayCommand, NO_HF, TestHome};

/// A settings file with no `[server] api_key` at all, Hugging Face off this
/// computer.
fn without_key() -> String {
    format!(
        "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\n\n[hf]\nbase_url = \"{NO_HF}\"\n"
    )
}

/// Writes `text` as the default settings file of `home`.
fn write_settings(home: &TestHome, text: &str) {
    let path = settings_path(home);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// `<home>/.runvil/<name>`.
fn runvil(home: &TestHome, name: &str) -> PathBuf {
    home.home().join(".runvil").join(name)
}

/// Starts a Gateway in `home` and stops it once live, waiting until its
/// lock is free; the key it published and the log it wrote.
fn run_once(home: &TestHome) -> (String, String) {
    let (gateway, found) = start_live(home, GatewayCommand::new(home)).unwrap();
    let log = fs::read_to_string(log_path(home)).unwrap();
    gateway.kill().unwrap();
    let lock = run_dir(home).join("gateway.instance.lock");
    drop(
        lock_file_within(&lock, LOCK_RELEASE_TIMEOUT)
            .unwrap()
            .unwrap(),
    );
    (found.api_key, log)
}

/// Every file under `folder`, with its bytes.
fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            let bytes = fs::read(&path).unwrap();
            found.push((path, bytes));
        }
    }
    found
}

fn holds(bytes: &[u8], text: &str) -> bool {
    bytes
        .windows(text.len())
        .any(|window| window == text.as_bytes())
}

fn is_new_key(key: &str) -> bool {
    key.len() == 64
        && key
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[test]
fn s2_15_a_file_with_no_key_gets_one_kept_across_restarts() {
    // Old bug https://github.com/cppalliance/runvil-gateway/issues/10: a
    // settings file without a usable key was refused, naming a setting that
    // does not exist. A file with no key at all now starts with the
    // Gateway's own (an empty key is still refused as `server.api_key`,
    // S-2.5).
    let home = TestHome::new("s2_15_a_file_with_no_key_gets_one_kept_across_restarts").unwrap();
    let settings = without_key();
    write_settings(&home, &settings);
    let (first, log) = run_once(&home);
    assert!(is_new_key(&first), "{first}");
    assert!(log.contains("a key was generated and saved"), "{log}");
    assert_eq!(fs::read_to_string(settings_path(&home)).unwrap(), settings);
    assert!(runvil(&home, "secret.key").is_file());
    assert!(runvil(&home, "gateway.secrets.toml").is_file());
    // The key's text is in no file but gateway.json: not the settings, not
    // the saved keys, not the log.
    for (path, bytes) in files(home.root()) {
        if path != discovery_path(&home) {
            assert!(!holds(&bytes, &first), "the key is in {}", path.display());
        }
    }
    let (second, log) = run_once(&home);
    assert_eq!(second, first);
    assert!(
        log.contains("the key the Gateway generated before is used"),
        "{log}"
    );
    assert!(!log.contains(&first), "{log}");
    assert_eq!(fs::read_to_string(settings_path(&home)).unwrap(), settings);
    home.remove().unwrap();
}

#[test]
fn s2_15_a_key_written_later_wins() {
    let home = TestHome::new("s2_15_a_key_written_later_wins").unwrap();
    write_settings(&home, &without_key());
    let (generated, _) = run_once(&home);
    assert!(is_new_key(&generated), "{generated}");
    let written = without_key().replace(
        "bind = \"127.0.0.1:0\"\n",
        "bind = \"127.0.0.1:0\"\napi_key = \"written-later\"\n",
    );
    write_settings(&home, &written);
    let (key, log) = run_once(&home);
    assert_eq!(key, "written-later");
    assert!(!log.contains("generated"), "{log}");
    // Taken out again, the saved key comes back.
    write_settings(&home, &without_key());
    let (again, _) = run_once(&home);
    assert_eq!(again, generated);
    home.remove().unwrap();
}

#[test]
fn s2_14_an_unreadable_store_still_starts_with_a_warning() {
    let home = TestHome::new("s2_14_an_unreadable_store_still_starts_with_a_warning").unwrap();
    write_settings(&home, &without_key());
    let (first, _) = run_once(&home);
    // A saved Hugging Face token whose nonce is not 12 bytes.
    let store = runvil(&home, "gateway.secrets.toml");
    let mut text = fs::read_to_string(&store).unwrap();
    text.push_str(
        "\n[[key]]\nsetting = \"hf.token\"\nversion = 1\nnonce = \"0707\"\nsealed = \"00\"\nsaved = \"2026-11-22T00:00:00Z\"\n",
    );
    fs::write(&store, &text).unwrap();
    let (second, log) = run_once(&home);
    assert_eq!(second, first);
    assert!(
        log.contains("the Hugging Face token (hf.token) saved from the Settings page cannot be read (its nonce is not 12 bytes); it must be entered again on the Settings page"),
        "{log}"
    );
    // The key file gone: a new key is made and saved, and the token must
    // still be entered again.
    fs::remove_file(runvil(&home, "secret.key")).unwrap();
    let (third, log) = run_once(&home);
    assert!(is_new_key(&third) && third != first, "{third}");
    assert!(log.contains("a new key was made and saved"), "{log}");
    assert!(log.contains("(hf.token)"), "{log}");
    let (fourth, _) = run_once(&home);
    assert_eq!(fourth, third);
    // A damaged key file is kept, and the Gateway still starts, with a key
    // for that run only.
    fs::write(runvil(&home, "secret.key"), "damaged\n").unwrap();
    let (fifth, log) = run_once(&home);
    assert!(is_new_key(&fifth) && fifth != third, "{fifth}");
    assert!(
        log.contains("is damaged (it should hold 64 hex characters)"),
        "{log}"
    );
    assert!(log.contains("for this run only"), "{log}");
    let (sixth, _) = run_once(&home);
    assert_ne!(sixth, fifth);
    assert_eq!(
        fs::read_to_string(runvil(&home, "secret.key")).unwrap(),
        "damaged\n"
    );
    home.remove().unwrap();
}
