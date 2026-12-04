//! Choosing the embedding model (S-15.39, S-2.7's `force`, S-2.9, S-15.37,
//! S-10.13) from outside: the built Gateway, the fake Hugging Face (never
//! the real one) and the fake llama-server.

use std::fmt::Write as _;

use gateway_conformance::http::exchange;
use gateway_conformance::{TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::hf::{self, HfConfig, ModelDetails};
use gateway_fakes::llama::{self, Control};
use serde_json::{Value, json};

use super::setup::Setup;

const DEFAULT: &str = "unsloth/bge-small-en-v1.5";
const FILE: &str = "bge-small-en-v1.5-F16.gguf";
const ROUTE: &str = "/v1/embeddings";

/// A Gateway whose Hugging Face is a fake holding the default's repo and
/// the repos the tests choose from.
fn setup(test: &str) -> Setup {
    Setup::hosted(
        test,
        &Control::default(),
        &["tiny"],
        "",
        |home: &TestHome| {
            let root = home.root().join("hf");
            for (repo, file) in [
                ("unsloth/bge-small-en-v1.5-GGUF", FILE),
                ("acme/plain-GGUF", "plain-F16.gguf"),
                ("acme/tagged-GGUF", "tagged-F16.gguf"),
                ("acme/untagged-GGUF", "untagged-F16.gguf"),
            ] {
                hf::add_file(&root, repo, file, b"GGUF for the fake").unwrap();
            }
            // The model pages of the repos that are not GGUF repos.
            for repo in ["acme/tagged", "acme/untagged"] {
                hf::add_file(&root, repo, "README.md", b"a model").unwrap();
            }
            let mut config = HfConfig::default();
            config.models.insert(
                "acme/tagged".to_owned(),
                ModelDetails {
                    tags: vec!["sentence-transformers".to_owned()],
                    ..ModelDetails::default()
                },
            );
            hf::write_config(&root, &config).unwrap();
            let server = FakeServer::start(&fake_exe("fake-hf").unwrap(), &root).unwrap();
            (server.url(), Some(server))
        },
    )
}

fn json_of(setup: &Setup, path: &str) -> Value {
    setup.get(path, true).json().unwrap()
}

/// The settings' revision now.
fn revision(setup: &Setup) -> String {
    json_of(setup, "/admin/config-dirty")["revision"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// One request with the key, `body` of `None` for none; the status and
/// the body as JSON (null when it is not).
fn send(setup: &Setup, method: &str, path: &str, body: Option<&str>) -> (u16, Value) {
    let mut text = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n{}\r\n",
        setup.found.port,
        setup.found.bearer()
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
    let answer = exchange(setup.found.port, &text).unwrap();
    (answer.status, answer.json().unwrap_or(Value::Null))
}

/// `PUT /admin/config` (a dry run when `dry`) with `[local]` set from
/// `keys` and `extra` beside `config`.
fn put(setup: &Setup, keys: &Value, extra: &Value, dry: bool) -> (u16, Value) {
    let mut config = json_of(setup, "/admin/config")["config"].clone();
    for (key, value) in keys.as_object().unwrap() {
        config["local"][key] = value.clone();
    }
    let mut body = json!({"config": config});
    for (key, value) in extra.as_object().unwrap() {
        body[key] = value.clone();
    }
    let query = if dry {
        "dry_run=true".to_owned()
    } else {
        format!("revision={}", revision(setup))
    };
    send(
        setup,
        "PUT",
        &format!("/admin/config?{query}"),
        Some(&body.to_string()),
    )
}

/// `[local] embedding_model` as `model`, staged.
fn choose(setup: &Setup, model: &str, extra: &Value, dry: bool) -> (u16, Value) {
    put(setup, &json!({"embedding_model": model}), extra, dry)
}

fn dirty(setup: &Setup) -> bool {
    json_of(setup, "/admin/config-dirty")["dirty"] == json!(true)
}

fn revert(setup: &Setup) {
    let (status, body) = send(setup, "POST", "/admin/config-revert", None);
    assert_eq!(status, 200, "{body}");
}

/// Stages `keys` of `[local]` (with `force`, so nothing is asked of
/// Hugging Face) and applies them.
fn change(setup: &Setup, keys: &Value) {
    let (status, body) = put(setup, keys, &json!({"force": true}), false);
    assert_eq!(status, 200, "{body}");
    let path = format!("/admin/config-apply?revision={}", revision(setup));
    let (status, body) = send(setup, "POST", &path, None);
    assert_eq!(status, 200, "{body}");
}

/// The command lines of the serving starts given `file`.
fn starts_of(setup: &Setup, file: &str) -> Vec<Vec<String>> {
    llama::runs(&setup.state_dir())
        .unwrap()
        .into_iter()
        .filter(|run| run.start.is_some())
        .filter(|run| run.args.argv.iter().any(|arg| arg.contains(file)))
        .map(|run| run.args.argv)
        .collect()
}

/// The value after `--n-gpu-layers` in `argv`.
fn layers(argv: &[String]) -> &str {
    let at = argv.iter().position(|arg| arg == "--n-gpu-layers").unwrap();
    &argv[at + 1]
}

#[test]
fn s15_39_a_chosen_model_is_checked_on_hugging_face_unless_forced() {
    let setup = setup("s15_39_choose");
    let none = json!({});
    // Not GGUF-named, no embedding tag: refused, nothing staged.
    let (status, body) = choose(&setup, "acme/untagged", &none, false);
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["error"]["type"], "invalid_request_error");
    assert_eq!(body["error"]["code"], "embedding_model_unverified");
    assert_eq!(
        body["error"]["message"],
        "Could not verify \"acme/untagged\" as an embedding model on Hugging Face (it may be the wrong model type, gated, or you may be offline)."
    );
    assert!(!dirty(&setup));
    // `force` skips the checks.
    let (status, _) = choose(&setup, "acme/untagged", &json!({"force": true}), false);
    assert_eq!(status, 200);
    assert!(dirty(&setup));
    revert(&setup);
    // An embedding tag, and files found: staged (a dry run checks too).
    let (status, body) = choose(&setup, "acme/tagged", &none, true);
    assert_eq!(status, 200, "{body}");
    let (status, body) = choose(&setup, "acme/tagged", &none, false);
    assert_eq!(status, 200, "{body}");
    assert!(dirty(&setup));
    revert(&setup);
    // A GGUF repo needs no tag, but its files must be found: the reason
    // is S-15.41's `error`.
    let (status, _) = choose(&setup, "acme/plain-GGUF", &none, false);
    assert_eq!(status, 200);
    revert(&setup);
    let (status, body) = choose(&setup, "acme/absent-GGUF", &none, false);
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["error"]["code"], "embedding_model_unverified");
    let message = body["error"]["message"].as_str().unwrap();
    assert!(
        message
            .starts_with("No GGUF embedder found for \"acme/absent-GGUF\" in acme/absent-GGUF: "),
        "{message}"
    );
    assert!(!dirty(&setup));
    let (status, _) = choose(&setup, "acme/absent-GGUF", &json!({"force": true}), false);
    assert_eq!(status, 200);
    revert(&setup);
    // A bad shape is a problem of S-2.4, even with force.
    let (status, body) = choose(&setup, "justaname", &json!({"force": true}), false);
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["error"]["code"], "config_write_rejected");
    setup.finish();
}

#[test]
fn s15_39_the_default_and_an_unchanged_choice_ask_nothing() {
    let setup = setup("s15_39_unchanged");
    let before = setup.hf_requests().len();
    // The default's name, and the choice already made, are not checked.
    let (status, _) = choose(&setup, DEFAULT, &json!({}), false);
    assert_eq!(status, 200);
    revert(&setup);
    let (status, _) = choose(&setup, "acme/untagged", &json!({"force": true}), false);
    assert_eq!(status, 200);
    let (status, body) = choose(&setup, "acme/untagged", &json!({}), false);
    assert_eq!(status, 200, "{body}");
    assert_eq!(setup.hf_requests().len(), before);
    revert(&setup);
    setup.finish();
}

#[test]
fn s15_37_s15_39_an_applied_choice_takes_a_helper_that_no_longer_matches_off() {
    let setup = setup("s15_37_replace");
    let embed = |setup: &Setup| {
        let answer = setup.post_whole(ROUTE, r#"{"input": "a"}"#, true);
        assert_eq!(answer.status, 200, "{}", answer.text());
    };
    embed(&setup);
    let first = starts_of(&setup, FILE);
    assert_eq!((first.len(), layers(&first[0])), (1, "-1"));
    // An apply that changes neither keeps the helper.
    change(&setup, &json!({"max_loaded_models": 2}));
    let state = json_of(&setup, "/admin/embedding-model");
    assert_eq!(state["helper_loaded"], true, "{state}");
    // A changed device: the helper is off the list and stopped at once.
    change(&setup, &json!({"embedding_device": "cpu"}));
    let state = json_of(&setup, "/admin/embedding-model");
    assert_eq!(
        (
            state["loaded"].clone(),
            state["helper_loaded"].clone(),
            state["device"].clone()
        ),
        (json!(false), json!(false), json!("cpu")),
        "{state}"
    );
    let list = json_of(&setup, "/v1/models");
    assert!(
        list["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["id"] != DEFAULT),
        "{list}"
    );
    // The next request adds a new helper with the new device.
    embed(&setup);
    let second = starts_of(&setup, FILE);
    assert_eq!((second.len(), layers(&second[1])), (2, "0"));
    // A changed model: the helper is replaced by the chosen model's.
    change(&setup, &json!({"embedding_model": "acme/plain-GGUF"}));
    let state = json_of(&setup, "/admin/embedding-model");
    assert_eq!(
        (
            state["embedding_model"].clone(),
            state["custom"].clone(),
            state["helper_loaded"].clone()
        ),
        (json!("acme/plain-GGUF"), json!(true), json!(false)),
        "{state}"
    );
    embed(&setup);
    let chosen = starts_of(&setup, "plain-F16.gguf");
    assert_eq!(chosen.len(), 1);
    assert!(chosen[0].iter().any(|arg| arg == "--embeddings"));
    setup.finish();
}
