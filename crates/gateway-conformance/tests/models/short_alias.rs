//! Milestone 16.36 (feature 10, part d), decision 512: a model loaded from
//! a file found on disk is started with `--alias <its public name>` and
//! gets that name in each request (S-9.9, S-4.2), so a chat reply's `model`
//! is the short name, streamed or not, whether the chat named the model by
//! its short name or by its old full name, and never shows a path; the
//! Harness client reads it (C-4.1). Models named in the settings keep
//! their own names (the other model tests).

use std::path::Path;

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{post, send_post};
use gateway_fakes::llama::Control;
use runvil::model::{CompletionOptions, Message};
use serde_json::{Value, json};

use super::chat::chats;
use super::harness_client::{client, round};
use super::list_names::{assert_no_path, gguf, put_by_hand};
use super::tests::{finish, launch, runs, setup, wait_for_list};

/// A chat with the key naming `model`, streamed or not: its status and
/// body.
fn chat(found: &Discovery, model: &str, stream: bool) -> (u16, String) {
    let body = json!({
        "model": model,
        "stream": stream,
        "messages": [{"role": "user", "content": "hi"}],
    });
    let mut connection = send_post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &body.to_string(),
    )
    .unwrap();
    if !stream {
        let answer = connection.read_response().unwrap();
        return (answer.status, answer.text());
    }
    let head = connection.read_head().unwrap();
    let mut text = Vec::new();
    while let Some(chunk) = connection.read_chunk().unwrap() {
        text.extend(chunk);
    }
    (head.status, String::from_utf8(text).unwrap())
}

/// Loads the model named exactly `file`'s path, with the key.
fn load(found: &Discovery, file: &Path) {
    let body = json!({"model": file.to_string_lossy()}).to_string();
    let answer = post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_no_path_in_json(&answer.text());
}

/// Checks a JSON answer names no `.gguf` file.
fn assert_no_path_in_json(text: &str) {
    assert!(!text.contains(".gguf"), "{text}");
}

#[test]
fn s9_9_s1_7_c4_1_a_file_s_model_server_and_replies_use_its_public_name() {
    let setup = setup(
        "s9_9_replies_use_the_public_name",
        &Control::default(),
        &[],
        "",
    );
    let file = put_by_hand(
        &setup.home,
        "Hand-Q4_K_M.gguf",
        &gguf("qwen3", 15, 40_960, None),
    );
    let (gateway, found) = launch(&setup);
    load(&found, &file);
    wait_for_list(&found, &["Hand-Q4_K_M"]);
    // The model server was started with the public name.
    let started = runs(&setup);
    let last = started.last().unwrap();
    assert_eq!(last.args.alias.as_deref(), Some("Hand-Q4_K_M"));
    assert_eq!(
        last.args.model.as_deref(),
        Some(file.to_string_lossy().as_ref())
    );
    // By the short name or the old full name, streamed or not.
    let full = file.to_string_lossy().into_owned();
    for name in ["Hand-Q4_K_M", full.as_str()] {
        for stream in [false, true] {
            let (status, text) = chat(&found, name, stream);
            assert_eq!(status, 200, "{name} {stream}: {text}");
            assert!(
                text.contains("\"model\":\"Hand-Q4_K_M\""),
                "{name} {stream}: {text}"
            );
            assert_no_path(&setup.home, &text);
        }
    }
    // Each request carried the public name.
    let sent: Vec<Value> = chats(&setup)
        .iter()
        .map(|request| serde_json::from_str::<Value>(&request.body).unwrap()["model"].clone())
        .collect();
    assert_eq!(sent.len(), 4);
    assert!(sent.iter().all(|model| model == "Hand-Q4_K_M"), "{sent:?}");
    // The Harness client reads the reply's model.
    let options = CompletionOptions::new("Hand-Q4_K_M");
    let (completion, _) = round(&client(&found), &[Message::user("Say hello.")], &options);
    assert_eq!(completion.unwrap().model(), "Hand-Q4_K_M");
    finish(setup, gateway);
}
