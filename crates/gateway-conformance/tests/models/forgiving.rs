//! Milestone 16.35 (feature 10, part c): forgiving names from outside.
//! With the key, a name in another letter case, a folder's name with a
//! quant or a tag, reaches a model the library knows (S-9.10 step 5,
//! S-9.13, S-9.14), on chat and on the load route (S-9.11); a quant that is
//! not on the computer is 404 listing the quants that are; a keyless chat
//! gets none of this (S-3.2, S-9.15); no answer shows a path (S-3.9).

use std::fs;
use std::path::PathBuf;

use gateway_conformance::TestHome;
use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::post;
use gateway_fakes::llama::Control;
use serde_json::{Value, json};

use super::chat::chats;
use super::list_names::{assert_no_path, gguf, keyless_chat};
use super::tests::{finish, get, launch, setup, wait_for_list, wait_for_log, wait_until};

/// Puts `name` into the folder `Qwen3-8B` of the test home's models folder,
/// a GGUF header with `file_type`; its path.
fn put_in_folder(home: &TestHome, name: &str, file_type: u32) -> PathBuf {
    let folder = home.home().join(".runvil").join("models").join("Qwen3-8B");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(name);
    fs::write(&file, gguf("qwen3", file_type, 40_960, None)).unwrap();
    file
}

/// A POST with the key to `path` naming `model`: its status and body.
fn with_key(found: &Discovery, path: &str, model: &str) -> (u16, String) {
    let body = if path == "/v1/chat/completions" {
        json!({"model": model, "messages": [{"role": "user", "content": "hi"}]})
    } else {
        json!({ "model": model })
    };
    let answer = post(found.port, path, &[&found.bearer()], &body.to_string()).unwrap();
    (answer.status, answer.text())
}

const CHAT: &str = "/v1/chat/completions";

#[test]
fn s9_13_s9_14_s9_10_s9_11_s9_15_s3_2_forgiving_names_with_the_key_and_never_without() {
    let setup = setup("s9_13_forgiving_names", &Control::default(), &[], "");
    put_in_folder(&setup.home, "Qwen3-8B-Q4_K_M.gguf", 15);
    let q8 = put_in_folder(&setup.home, "Qwen3-8B-Q8_0.gguf", 7);
    let (gateway, found) = launch(&setup);
    wait_until("the library to know both files", || {
        let library = get(&found, "/admin/library").to_string();
        (library.contains("Qwen3-8B-Q4_K_M") && library.contains("Qwen3-8B-Q8_0")).then_some(())
    });
    // The load route takes a folder's name and a quant, any letter case.
    let (status, text) = with_key(&found, "/admin/load-model", " QWEN3-8B : q8_0 ");
    assert_eq!(status, 200, "{text}");
    assert_no_path(&setup.home, &text);
    wait_for_list(&found, &["Qwen3-8B-Q8_0"]);
    // Chat: the file's name in another letter case reaches it, and its
    // model server gets the name it was started with, the model's public
    // name (decision 512).
    let (status, text) = with_key(&found, CHAT, "qwen3-8b-q8_0");
    assert_eq!(status, 200, "{text}");
    let sent: Value = serde_json::from_str(&chats(&setup).last().unwrap().body).unwrap();
    assert_eq!(sent["model"], "Qwen3-8B-Q8_0", "{sent}");
    assert!(q8.is_file());
    wait_for_log(&setup.home, "model \"qwen3-8b-q8_0\" matched model \"");
    // A tag: the preferred quant, which is not loaded (S-10.3).
    let (status, text) = with_key(&found, CHAT, "Qwen3-8B:latest");
    assert_eq!(status, 503, "{text}");
    assert!(text.contains("`Qwen3-8B-Q4_K_M`"), "{text}");
    assert_no_path(&setup.home, &text);
    // A quant that is not on the computer, on chat and on the load route.
    let missing = "is downloaded, but the quant";
    for (path, name, quant) in [
        (CHAT, " Qwen3-8B:Q6_K ", "Q6_K"),
        ("/admin/load-model", "qwen3-8b:iq2_m", "iq2_m"),
    ] {
        let (status, text) = with_key(&found, path, name);
        assert_eq!(status, 404, "{path} {text}");
        let model = name.trim().rsplit_once(':').unwrap().0;
        let expected = format!(
            "The model '{model}' {missing} '{quant}' is not. Available quants: Q4_K_M, Q8_0."
        );
        assert!(text.contains(&expected), "{text}");
        assert!(text.contains("invalid_request_error"), "{text}");
        assert!(text.contains("model_not_found"), "{text}");
        assert_no_path(&setup.home, &text);
    }
    // Keyless: exact names, aliases and public names only.
    let (status, text) = keyless_chat(&found, "Qwen3-8B-Q8_0");
    assert_eq!(status, 200, "{text}");
    for name in ["qwen3-8b-q8_0", "Qwen3-8B:Q8_0", "Qwen3-8B:Q6_K"] {
        let (status, text) = keyless_chat(&found, name);
        assert_eq!(status, 404, "{name}: {text}");
        assert!(
            text.contains(&format!("The model `{name}` does not exist.")),
            "{text}"
        );
    }
    finish(setup, gateway);
}
