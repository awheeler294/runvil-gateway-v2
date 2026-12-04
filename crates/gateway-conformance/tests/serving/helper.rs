//! The default embedding helper from outside (S-15.32, S-15.36, S-15.37,
//! S-15.40 to S-15.42, S-10.13, S-9.21): the built Gateway adds it on
//! first need, downloads its model from the fake Hugging Face (never the
//! real one) and starts the fake llama-server for it with fixed layers.

use gateway_conformance::{TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::hf::{self, HfConfig};
use gateway_fakes::llama::{self, Control};
use serde_json::{Value, json};

use super::setup::Setup;

const HELPER: &str = "unsloth/bge-small-en-v1.5";
const REPO: &str = "unsloth/bge-small-en-v1.5-GGUF";
const FILE: &str = "bge-small-en-v1.5-F16.gguf";
const ROUTE: &str = "/v1/embeddings";

/// A Gateway whose profile loads `models` and whose Hugging Face is the
/// fake, holding the helper's repo; `extra` is more settings.
fn setup(test: &str, models: &[&str], extra: &str) -> Setup {
    Setup::hosted(
        test,
        &Control::default(),
        models,
        extra,
        |home: &TestHome| {
            let root = home.root().join("hf");
            hf::add_file(&root, REPO, FILE, b"GGUF for the fake").unwrap();
            hf::write_config(&root, &HfConfig::default()).unwrap();
            let server = FakeServer::start(&fake_exe("fake-hf").unwrap(), &root).unwrap();
            (server.url(), Some(server))
        },
    )
}

/// The command lines of the serving starts that were given `file`.
fn starts_of(setup: &Setup, file: &str) -> Vec<Vec<String>> {
    llama::runs(&setup.state_dir())
        .unwrap()
        .into_iter()
        .filter(|run| run.start.is_some())
        .filter(|run| run.args.argv.iter().any(|arg| arg.contains(file)))
        .map(|run| run.args.argv)
        .collect()
}

fn json_of(setup: &Setup, method: &str, path: &str, body: &str) -> (u16, Value) {
    let answer = if method == "GET" {
        setup.get(path, true)
    } else {
        setup.post_whole(path, body, true)
    };
    (answer.status, answer.json().unwrap_or(Value::Null))
}

#[test]
fn s15_32_s15_36_s15_37_the_helper_is_downloaded_and_started_on_first_need_with_fixed_layers() {
    let setup = setup("s15_37_helper_first_need", &["tiny"], "");
    // Before the first need: nothing downloaded, the state tells so.
    let (status, state) = json_of(&setup, "GET", "/admin/embedding-model", "");
    assert_eq!(status, 200);
    assert_eq!(
        state,
        json!({"embedding_model": HELPER, "gguf_repo": REPO, "default_model": HELPER,
            "default_gguf_repo": REPO, "custom": false, "loaded": false,
            "helper_loaded": false, "device": "auto"})
    );
    assert!(setup.hf_requests().is_empty());
    let (status, plan) = json_of(
        &setup,
        "GET",
        &format!("/admin/embedding-model/resolve?model={HELPER}"),
        "",
    );
    assert_eq!(status, 200, "{plan}");
    assert_eq!(plan["repo"], REPO);
    assert_eq!(plan["files"], json!([FILE]));
    assert_eq!(
        (plan["on_disk"].clone(), plan["error"].clone()),
        (json!(false), Value::Null)
    );
    assert_eq!(plan["size_bytes"], 17);
    // No model: the one model known is a chat model, so the helper answers.
    let answer = setup.post_whole(ROUTE, r#"{"input": ["one", "two"]}"#, true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["data"].as_array().unwrap().len(), 2);
    assert!(!setup.hf_requests().is_empty());
    // Started in embedding mode with fixed layers: `auto` found the fake
    // card with room, so every layer is on it; the chat model is no
    // embedding model and runs as ever.
    let helper = starts_of(&setup, FILE);
    assert_eq!(helper.len(), 1);
    let at = helper[0]
        .iter()
        .position(|arg| arg == "--embeddings")
        .unwrap();
    assert_eq!(
        helper[0][at..at + 5],
        ["--embeddings", "--n-gpu-layers", "-1", "--fit", "off"]
    );
    assert!(
        !starts_of(&setup, "tiny.gguf")[0]
            .iter()
            .any(|arg| arg == "--embeddings")
    );
    // Listed beside the chat model while ready, named as the setting says.
    let list: Value = setup.get("/v1/models", true).json().unwrap();
    let ids: Vec<&str> = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"tiny") && ids.contains(&HELPER), "{ids:?}");
    let (_, state) = json_of(&setup, "GET", "/admin/embedding-model", "");
    assert_eq!(
        (state["loaded"].clone(), state["helper_loaded"].clone()),
        (json!(true), json!(true))
    );
    let (_, plan) = json_of(
        &setup,
        "GET",
        &format!("/admin/embedding-model/resolve?model={HELPER}"),
        "",
    );
    assert_eq!(
        (plan["on_disk"].clone(), plan["size_bytes"].clone()),
        (json!(true), Value::Null)
    );
    // A second request, or one naming the chat model or the helper by its
    // GGUF repo, goes to the same helper: no new download or start.
    let downloads = setup.hf_requests().len();
    for body in [
        json!({"model": "tiny", "input": "a"}),
        json!({"model": REPO, "input": "a"}),
        json!({"model": format!("{REPO}:F16"), "input": "a"}),
        json!({"input": "a"}),
    ] {
        let answer = setup.post_whole(ROUTE, &body.to_string(), true);
        assert_eq!(answer.status, 200, "{body}: {}", answer.text());
    }
    assert_eq!(setup.hf_requests().len(), downloads);
    assert_eq!(starts_of(&setup, FILE).len(), 1);
    assert_eq!(starts_of(&setup, "tiny.gguf").len(), 1);
    setup.finish();
}

#[test]
fn s15_37_the_device_setting_cpu_puts_no_layer_on_a_card() {
    let setup = setup(
        "s15_37_helper_cpu",
        &["tiny"],
        "[local]\nembedding_device = \"cpu\"\n",
    );
    let answer = setup.post_whole(ROUTE, r#"{"model": "tiny", "input": "a"}"#, true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let helper = starts_of(&setup, FILE);
    let at = helper[0]
        .iter()
        .position(|arg| arg == "--n-gpu-layers")
        .unwrap();
    assert_eq!(
        helper[0][at..at + 4],
        ["--n-gpu-layers", "0", "--fit", "off"]
    );
    let (_, state) = json_of(&setup, "GET", "/admin/embedding-model", "");
    assert_eq!(state["device"], "cpu");
    setup.finish();
}

#[test]
fn s10_13_s15_42_the_helper_takes_no_room_is_never_unloaded_for_room_and_unloads_on_its_own_route()
{
    let setup = setup("s10_13_helper_room", &["tiny", "other"], "");
    // The profile loaded both at start (S-10.32); free `other` again.
    let (status, _) = json_of(
        &setup,
        "POST",
        "/admin/unload-model",
        r#"{"model": "other"}"#,
    );
    assert_eq!(status, 200);
    let answer = setup.post_whole(ROUTE, r#"{"input": "a"}"#, true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    // With one model allowed at a time and `tiny` and the helper loaded: a
    // load of `other` unloads `tiny` only (S-10.11).
    let (status, loaded) = json_of(&setup, "POST", "/admin/load-model", r#"{"model": "other"}"#);
    assert_eq!(status, 200, "{loaded}");
    assert_eq!(loaded["evicted"], json!(["tiny"]));
    let (_, state) = json_of(&setup, "GET", "/admin/embedding-model", "");
    assert_eq!(state["helper_loaded"], true, "the helper stayed");
    // Its own route unloads it, and the next request starts it again.
    let (status, state) = json_of(&setup, "POST", "/admin/embedding-model/unload", "");
    assert_eq!(status, 200);
    assert_eq!(
        (state["loaded"].clone(), state["helper_loaded"].clone()),
        (json!(false), json!(false))
    );
    let answer = setup.post_whole(ROUTE, r#"{"model": "other", "input": "a"}"#, true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(starts_of(&setup, FILE).len(), 2);
    // Only the helper's repo was fetched, and once (its files stayed).
    let fetched = setup.hf_requests();
    assert!(
        fetched.iter().filter(|r| r.path().ends_with(FILE)).count() <= 1,
        "{fetched:?}"
    );
    setup.finish();
}

#[test]
fn s15_40_s15_41_s15_42_the_routes_need_the_key_and_a_bad_name_is_refused() {
    let setup = setup("s15_40_helper_routes", &["tiny"], "");
    for (method, path) in [
        ("GET", "/admin/embedding-model"),
        ("GET", "/admin/embedding-model/resolve?model=a%2Fb"),
        ("POST", "/admin/embedding-model/unload"),
    ] {
        let answer = if method == "GET" {
            setup.get(path, false)
        } else {
            setup.post_whole(path, "", false)
        };
        assert_eq!(answer.status, 401, "{path}");
    }
    let answer = setup.get("/admin/embedding-model/resolve?model=nonsense", true);
    assert_eq!(answer.status, 400);
    let body: Value = answer.json().unwrap();
    assert_eq!(body["error"]["code"], "malformed_request");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("give org/repo or org/repo:QUANT")
    );
    // A repo the fake Hugging Face does not hold: no files, and why.
    let answer = setup.get(
        "/admin/embedding-model/resolve?model=nobody%2Fnothing",
        true,
    );
    assert_eq!(answer.status, 200);
    let body: Value = answer.json().unwrap();
    assert_eq!(body["files"], Value::Null);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .starts_with("No GGUF embedder found for \"nobody/nothing\" in nobody/nothing-GGUF: ")
    );
    setup.finish();
}
