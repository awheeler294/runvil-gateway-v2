//! Milestone 16.33 (feature 10, part a): the model list from outside. A
//! model file put into the models folder by hand, loaded while the Gateway
//! runs, is listed by its public name (S-9.9), never its path, with what
//! its file's header says (S-9.16: an embedding model, its quant, its own
//! context); Workshop's chat client reads the list and chats with that
//! name (C-5.1, C-5.2); `/admin/status`'s `models` follows the list
//! (S-10.24), and so does `loading_models`; a chat naming the file by its
//! public name while it is not ready is refused without its path (S-3.9);
//! a trailing `/` makes no difference (S-9.1).

use std::fs;
use std::path::{Path, PathBuf};

use gateway_conformance::TestHome;
use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::send_post;
use gateway_conformance::http::{post, request};
use gateway_fakes::llama::{self, Control, Start};
use harness_gateway_client::fetch_model_catalog;
use runvil::model::{CompletionOptions, CompletionResult, Message};
use serde_json::{Value, json};

use super::harness_client::{api_root, block_on, client, round};
use super::tests::{finish, get, launch, setup, wait_for_list, wait_until};

/// A GGUF header (version 3): an architecture, a file type, a context
/// length and, when given, a pooling type.
pub(super) fn gguf(
    architecture: &str,
    file_type: u32,
    context: u32,
    pooling: Option<u32>,
) -> Vec<u8> {
    let mut kv = Vec::new();
    let mut count = 0u64;
    let mut key = |name: &str, kind: u32, value: &[u8]| {
        count += 1;
        kv.extend(u64::try_from(name.len()).unwrap().to_le_bytes());
        kv.extend(name.as_bytes());
        kv.extend(kind.to_le_bytes());
        kv.extend(value);
    };
    let mut text = u64::try_from(architecture.len())
        .unwrap()
        .to_le_bytes()
        .to_vec();
    text.extend(architecture.as_bytes());
    key("general.architecture", 8, &text);
    key("general.file_type", 4, &file_type.to_le_bytes());
    key(
        &format!("{architecture}.context_length"),
        4,
        &context.to_le_bytes(),
    );
    if let Some(pooling) = pooling {
        key(
            &format!("{architecture}.pooling_type"),
            4,
            &pooling.to_le_bytes(),
        );
    }
    let mut out = b"GGUF".to_vec();
    out.extend(3u32.to_le_bytes());
    out.extend(0u64.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(kv);
    out
}

/// Puts `bytes` into the test home's models folder as `name`; its path.
pub(super) fn put_by_hand(home: &TestHome, name: &str, bytes: &[u8]) -> PathBuf {
    let models = home.home().join(".runvil").join("models");
    fs::create_dir_all(&models).unwrap();
    let file = models.join(name);
    fs::write(&file, bytes).unwrap();
    file
}

/// Loads the model named exactly `file`'s path, with the key.
fn load(found: &Discovery, file: &Path) {
    let body = json!({"model": file.to_string_lossy()}).to_string();
    let answer = post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
}

/// Checks `text` names neither the test's folder (where every real path
/// lies, as it may be written) nor a model file.
pub(super) fn assert_no_path(home: &TestHome, text: &str) {
    let root = home.root().display().to_string();
    for real in [
        root.clone(),
        root.replace('\\', "/"),
        root.replace('\\', "\\\\"),
    ] {
        assert!(!text.contains(&real), "{text}");
    }
    assert!(!text.contains(".gguf"), "{text}");
}

/// A keyless chat naming `model`: its status and body.
pub(super) fn keyless_chat(found: &Discovery, model: &str) -> (u16, String) {
    let body = json!({"model": model, "messages": [{"role": "user", "content": "hi"}]});
    let answer = post(found.port, "/v1/chat/completions", &[], &body.to_string()).unwrap();
    (answer.status, answer.text())
}

#[test]
fn s9_2_s9_9_s9_16_s6_21_s10_24_c5_1_c5_2_a_file_found_on_disk_is_listed_by_its_public_name() {
    let setup = setup(
        "s9_9_a_file_found_on_disk_is_listed",
        &Control::default(),
        &[],
        "",
    );
    let chat_file = put_by_hand(
        &setup.home,
        "Hand-Q4_K_M.gguf",
        &gguf("qwen3", 15, 40_960, None),
    );
    let vectors = put_by_hand(
        &setup.home,
        "Vectors.gguf",
        &gguf("qwen3", 1, 2048, Some(1)),
    );
    let (gateway, found) = launch(&setup);
    load(&found, &chat_file);
    let list = wait_for_list(&found, &["Hand-Q4_K_M"]);
    let created = list["data"][0]["created"].clone();
    assert_eq!(
        list["data"][0],
        json!({
            "id": "Hand-Q4_K_M", "object": "model", "created": created,
            "owned_by": "runvil-gateway", "kind": "chat", "description": "",
            "context": 32_768, "thinking": "switchable", "images": false,
            "parallel_tool_calls": true, "quant": "Q4_K_M", "native_context": 40_960,
        })
    );
    // No path anywhere in the list, keyless callers included.
    let raw = request(found.port, "GET", "/v1/models", &[]).unwrap();
    assert_eq!(raw.status, 200, "{}", raw.text());
    assert!(!raw.text().contains(".gguf"), "{}", raw.text());
    assert_eq!(
        get(&found, "/admin/status")["models"],
        json!(["Hand-Q4_K_M"])
    );
    // Workshop's chat client reads the list and chats with the name it
    // shows (C-5.1, C-5.2).
    let catalog = block_on(fetch_model_catalog(&api_root(&found), &found.api_key)).unwrap();
    let ids: Vec<&str> = catalog
        .models()
        .iter()
        .map(|model| model.id().name())
        .collect();
    assert_eq!(ids, ["Hand-Q4_K_M"]);
    let options = CompletionOptions::new("Hand-Q4_K_M");
    let (completion, _) = round(&client(&found), &[Message::user("Say hello.")], &options);
    assert_eq!(
        completion.unwrap().result(),
        &CompletionResult::Text("Hello from the fake llama-server.".to_owned())
    );
    // A file whose header's pooling type makes it an embedding model.
    load(&found, &vectors);
    let list = wait_for_list(&found, &["Vectors"]);
    let entry = &list["data"][0];
    assert_eq!(entry["kind"], "embedding", "{entry}");
    assert_eq!(entry["thinking"], "never", "{entry}");
    assert_eq!(entry["parallel_tool_calls"], false, "{entry}");
    assert_eq!(entry["quant"], "F16", "{entry}");
    assert_eq!(entry["native_context"], 2048, "{entry}");
    assert_eq!(entry["context"], 2048, "{entry}");
    // The Harness client still accepts the list.
    let catalog = block_on(fetch_model_catalog(&api_root(&found), &found.api_key)).unwrap();
    assert_eq!(catalog.models().len(), 1);
    // The first file is unloaded now: a keyless chat naming it by its
    // public name is refused without its path.
    let (status, text) = keyless_chat(&found, "Hand-Q4_K_M");
    assert_eq!(status, 503, "{text}");
    assert!(text.contains("model_not_loaded"), "{text}");
    assert!(text.contains("Hand-Q4_K_M"), "{text}");
    assert_no_path(&setup.home, &text);
    finish(setup, gateway);
}

#[test]
fn s10_24_s3_9_a_file_loading_is_shown_and_refused_by_its_public_name() {
    let held = Control::every_start(Start {
        load_until_released: true,
        ..Start::default()
    });
    let setup = setup("s10_24_a_file_loading", &held, &[], "");
    let file = put_by_hand(
        &setup.home,
        "Hand-Q4_K_M.gguf",
        &gguf("qwen3", 15, 40_960, None),
    );
    let (gateway, found) = launch(&setup);
    let body = json!({"model": file.to_string_lossy()}).to_string();
    let mut loading =
        send_post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    wait_until("the file loading", || {
        let status = get(&found, "/admin/status");
        (status["loading_models"] == json!(["Hand-Q4_K_M"])).then_some(())
    });
    let (status, text) = keyless_chat(&found, "Hand-Q4_K_M");
    assert_eq!(status, 503, "{text}");
    assert!(text.contains("model_loading"), "{text}");
    assert_no_path(&setup.home, &text);
    llama::release_load(&setup.state).unwrap();
    let answer = loading.read_response().unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    wait_for_list(&found, &["Hand-Q4_K_M"]);
    finish(setup, gateway);
}

#[test]
fn s9_1_s3_2_a_trailing_slash_makes_no_difference() {
    let control = Control::default();
    let setup = setup("s9_1_a_trailing_slash", &control, &[("tiny", "")], "");
    let (gateway, found) = launch(&setup);
    let list = wait_for_list(&found, &["tiny"]);
    for headers in [vec![found.bearer()], vec![]] {
        let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
        let answer = request(found.port, "GET", "/v1/models/", &headers).unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        let body: Value = answer.json().unwrap();
        assert_eq!(body, list);
    }
    finish(setup, gateway);
}
