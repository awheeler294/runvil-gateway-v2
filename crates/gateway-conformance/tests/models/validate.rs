//! "Would it load?" from outside (milestone 24.5, feature 11):
//! `POST /admin/validate-model` (S-9.20, S-9.21): the answer's fields read
//! from the model file's header without loading it, what a load would
//! unload and whether it would be refused as busy, the errors in their
//! order, nothing loaded, downloaded or unloaded, the key needed (S-3.2)
//! and the cross-site check (S-3.18). The memory estimate's fields (`fits`,
//! `estimate`) and S-12's checks (`invalid_gpus`, `invalid_load_settings`,
//! `co_residency_refused`) are feature 13's and are not tested here.

use std::fmt::Write as _;
use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::http::request;
use gateway_fakes::llama::{self, Control, Hold, Reply, Start};
use serde_json::{Value, json};

use super::list_names::{assert_no_path, put_by_hand};
use super::loads::{call, send, with_other};
use super::room::{held_chat, local, wait_for_chats};
use super::tests::{NAME, finish, get, launch, model_file, runs, setup, toml_path, wait_for_list};

/// A second profile model of `with_other`'s, and the one outside it.
const SECOND: &str = "second";
const OTHER: &str = "other";

/// A GGUF header (version 3): text keys and number keys (all 32-bit).
fn gguf(texts: &[(&str, &str)], numbers: &[(&str, u32)]) -> Vec<u8> {
    let mut kv = Vec::new();
    let mut count = 0u64;
    let mut key = |name: &str, kind: u32, value: &[u8]| {
        count += 1;
        kv.extend(u64::try_from(name.len()).unwrap().to_le_bytes());
        kv.extend(name.as_bytes());
        kv.extend(kind.to_le_bytes());
        kv.extend(value);
    };
    for (name, value) in texts {
        let mut bytes = u64::try_from(value.len()).unwrap().to_le_bytes().to_vec();
        bytes.extend(value.as_bytes());
        key(name, 8, &bytes);
    }
    for (name, value) in numbers {
        key(name, 4, &value.to_le_bytes());
    }
    let mut out = b"GGUF".to_vec();
    out.extend(3u32.to_le_bytes());
    out.extend(0u64.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(kv);
    out
}

/// A mixture-of-experts model's header: 36 blocks, 2 of them dense.
fn experts(template: &str) -> Vec<u8> {
    gguf(
        &[
            ("general.architecture", "qwen3moe"),
            ("tokenizer.chat_template", template),
        ],
        &[
            ("general.file_type", 15),
            ("qwen3moe.context_length", 40_960),
            ("qwen3moe.block_count", 36),
            ("qwen3moe.leading_dense_block_count", 2),
            ("qwen3moe.expert_count", 128),
        ],
    )
}

/// A dense model's header: 28 blocks.
fn dense() -> Vec<u8> {
    gguf(
        &[("general.architecture", "qwen3")],
        &[
            ("general.file_type", 15),
            ("qwen3.context_length", 8192),
            ("qwen3.block_count", 28),
        ],
    )
}

/// `POST /admin/validate-model` with `body`: the status and the body.
fn validate(found: &Discovery, body: &Value) -> (u16, Value) {
    call(found, "/admin/validate-model", body)
}

/// The model names `/v1/models` lists now.
fn listed(found: &Discovery) -> Value {
    get(found, "/v1/models")["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].clone())
        .collect()
}

#[test]
fn s9_20_s9_21_a_valid_model_is_described_from_its_header_and_nothing_changes() {
    let setup = with_other("validate_valid", &Control::default(), &[(NAME, "")]);
    fs::write(model_file(&setup.home, NAME), experts("{{ messages }}")).unwrap();
    fs::write(model_file(&setup.home, OTHER), dense()).unwrap();
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let starts = runs(&setup).len();
    // The model that is loaded.
    let (status, body) = validate(&found, &json!({"model": NAME}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!({
            "valid": true, "message": "Model identifier is valid.", "model": NAME,
            "loaded": true, "gguf": true, "vision": false, "embedding": false,
            "native_context": 40_960, "layer_count": 36, "expert_layer_count": 34,
            "chat_template": null, "quant": "Q4_K_M", "downloaded": true,
            "fits": null, "estimate": null, "would_unload": [], "busy": false
        })
    );
    // The template only when asked for.
    let (_, body) = validate(
        &found,
        &json!({"model": NAME, "return_chat_template": true}),
    );
    assert_eq!(body["chat_template"], "{{ messages }}");
    // A dense model that is not loaded: no experts; the one loaded would
    // give way (the limit is 1).
    let (status, body) = validate(&found, &json!({"model": OTHER}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["loaded"], false);
    assert_eq!(body["layer_count"], 28);
    assert_eq!(body["expert_layer_count"], 0);
    assert_eq!(body["native_context"], 8192);
    assert_eq!(body["would_unload"], json!([NAME]));
    assert_eq!(body["busy"], false);
    // Nothing was loaded or unloaded.
    assert_eq!(listed(&found), json!([NAME]));
    assert_eq!(runs(&setup).len(), starts);
    finish(setup, gateway);
}

#[test]
fn s9_21_s10_11_a_limit_of_two_names_the_least_recently_used_and_unloads_nothing() {
    let setup = with_other(
        "validate_room",
        &Control::default(),
        &[(NAME, ""), (SECOND, "")],
    );
    fs::write(model_file(&setup.home, OTHER), dense()).unwrap();
    local(&setup, "max_loaded_models = 2");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME, SECOND]);
    let (_, body) = validate(&found, &json!({"model": OTHER, "keep_loaded": true}));
    assert_eq!(body["would_unload"], json!([NAME]), "{body}");
    let (_, body) = validate(&found, &json!({"model": OTHER, "allow_partial_fit": false}));
    assert_eq!(body["busy"], false, "{body}");
    wait_for_list(&found, &[NAME, SECOND]);
    finish(setup, gateway);
}

#[test]
fn s9_21_s10_7_s10_11_busy_is_true_when_every_model_is_answering() {
    let control = Control::every_start(Start {
        reply: Reply {
            hold: Some(Hold::BeforeHeaders),
            ..Reply::default()
        },
        ..Start::default()
    });
    let setup = with_other("validate_busy", &control, &[(NAME, "")]);
    fs::write(model_file(&setup.home, OTHER), dense()).unwrap();
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let chat = held_chat(&found, NAME);
    wait_for_chats(&setup, 1);
    let (status, body) = validate(&found, &json!({"model": OTHER}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        (&body["busy"], &body["would_unload"]),
        (&json!(true), &json!([]))
    );
    llama::release(&setup.state).unwrap();
    let _ = chat.join();
    // Once it answers nothing, it would give way.
    let (_, body) = validate(&found, &json!({"model": OTHER}));
    assert_eq!(
        (&body["busy"], &body["would_unload"]),
        (&json!(false), &json!([NAME]))
    );
    finish(setup, gateway);
}

#[test]
fn s9_20_the_errors_come_in_their_order() {
    let extra = "[[endpoint]]\nid = \"far\"\nbase_url = \"http://127.0.0.1:9/v1/\"\napi_key = \"k\"\n\n\
                 [[model]]\nname = \"far/chat\"\nupstream = \"x\"\ncontext = 8192\nendpoints = [\"far\"]\n";
    let setup = setup("validate_errors", &Control::default(), &[], extra);
    let by_hand = put_by_hand(&setup.home, "Hand-Q4_K_M.gguf", b"GGUF but not really");
    let gone = setup.home.root().join("gguf").join("gone.gguf");
    let settings = settings_path(&setup.home);
    let mut text = fs::read_to_string(&settings).unwrap();
    write!(
        text,
        "\n[[local_model]]\nname = \"gone\"\nsource = \"{}\"\n",
        toml_path(&gone)
    )
    .unwrap();
    fs::write(&settings, text).unwrap();
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["far/chat"]);
    let code = |body: &Value| body["error"]["code"].as_str().unwrap().to_owned();
    // Not JSON, not an object, no model, not text.
    for raw in ["nope", "[1]", "{}", "{\"model\": 3}"] {
        let answer = send(&found, "/admin/validate-model", &[&found.bearer()], raw);
        assert_eq!(answer.status, 400, "{raw}");
        assert_eq!(code(&answer.json().unwrap()), "malformed_request", "{raw}");
    }
    // A flag that is not true or false comes before the model is looked for.
    for flag in ["keep_loaded", "allow_partial_fit", "return_chat_template"] {
        let (status, body) = validate(&found, &json!({"model": "nothing", flag: "yes"}));
        assert_eq!(status, 400, "{flag}: {body}");
        assert_eq!(code(&body), "malformed_request");
        assert_eq!(
            body["error"]["message"],
            format!("`{flag}` must be true or false")
        );
    }
    let (status, body) = validate(&found, &json!({"model": "nothing"}));
    assert_eq!(
        (status, code(&body).as_str()),
        (404, "model_not_found"),
        "{body}"
    );
    let (status, body) = validate(&found, &json!({"model": "far/chat"}));
    assert_eq!(
        (status, code(&body).as_str()),
        (400, "model_not_local"),
        "{body}"
    );
    assert_eq!(
        body["error"]["message"],
        "`far/chat` is an online model; there is nothing to load"
    );
    // A file that is not GGUF.
    let (status, body) = validate(&found, &json!({"model": by_hand.to_string_lossy()}));
    assert_eq!((status, code(&body).as_str()), (400, "not_gguf"), "{body}");
    assert_no_path(&setup.home, &body.to_string());
    // A `source` whose file is missing, without its path for a key holder.
    let (status, body) = validate(&found, &json!({"model": "gone"}));
    assert_eq!(
        (status, code(&body).as_str()),
        (400, "model_file_missing"),
        "{body}"
    );
    assert_no_path(&setup.home, &body.to_string());
    assert_eq!(listed(&found), json!(["far/chat"]));
    finish(setup, gateway);
}

#[test]
fn s9_20_a_model_not_downloaded_yet_is_valid_with_no_header_fields() {
    let extra = "[[local_model]]\nname = \"remote\"\nsource = \"acme/tiny-GGUF:Q4_K_M\"\n";
    let setup = setup("validate_hub", &Control::default(), &[], extra);
    let (gateway, found) = launch(&setup);
    let (status, body) = validate(&found, &json!({"model": "remote"}));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["valid"], true);
    assert_eq!(body["downloaded"], false);
    assert_eq!(body["loaded"], false);
    for field in [
        "native_context",
        "layer_count",
        "expert_layer_count",
        "chat_template",
        "fits",
        "estimate",
    ] {
        assert_eq!(body[field], Value::Null, "{field}");
    }
    assert_eq!(body["quant"], "Q4_K_M");
    assert_eq!(body["would_unload"], json!([]));
    finish(setup, gateway);
}

#[test]
fn s9_20_s3_2_s3_4_s3_18_s3_9_the_key_is_needed_another_website_is_refused_and_no_path_is_shown() {
    let setup = setup("validate_access", &Control::default(), &[], "");
    let file = put_by_hand(&setup.home, "Hand-Q4_K_M.gguf", &dense());
    let (gateway, found) = launch(&setup);
    let body = json!({"model": file.to_string_lossy()});
    let answer = request(found.port, "POST", "/admin/validate-model", &[]);
    assert_eq!(answer.unwrap().status, 401);
    let bearer = found.bearer();
    let answer = send(
        &found,
        "/admin/validate-model",
        &[&bearer, "Origin: http://evil.example"],
        &body.to_string(),
    );
    assert_eq!(answer.status, 403, "{}", answer.text());
    // A model found by its file's path is shown by its public name, with
    // no path in the answer.
    let (status, answer) = validate(&found, &body);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["model"], "Hand-Q4_K_M");
    assert_no_path(&setup.home, &answer.to_string());
    finish(setup, gateway);
}

/// A model file held open by this test so that nothing else may open it
/// (Windows only: a sharing refusal is a file that cannot be read).
#[cfg(windows)]
#[test]
fn s9_20_a_model_file_that_cannot_be_read_is_model_unreadable_without_its_path() {
    use std::os::windows::fs::OpenOptionsExt as _;

    let setup = setup("validate_unreadable", &Control::default(), &[], "");
    let held = put_by_hand(&setup.home, "Held-Q4_K_M.gguf", &dense());
    let (gateway, found) = launch(&setup);
    // Listed first, then shared with nobody.
    let (status, _) = validate(&found, &json!({"model": held.to_string_lossy()}));
    assert_eq!(status, 200);
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&held)
        .unwrap();
    let (status, body) = validate(&found, &json!({"model": held.to_string_lossy()}));
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"]["code"], "model_unreadable", "{body}");
    assert_no_path(&setup.home, &body.to_string());
    drop(lock);
    finish(setup, gateway);
}
