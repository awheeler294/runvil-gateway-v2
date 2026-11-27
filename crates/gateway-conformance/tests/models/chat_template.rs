//! Milestone 16.36 (feature 10, part d): a model's built-in chat template,
//! `GET /admin/model-chat-template?model=` (S-9.19), from outside: read
//! from its file's header without loading it, by exact name, alias or
//! public name (S-9.11); `null` for a file without one, one over 512 KiB
//! or a name that is no local model; 400 for a missing `model` and for an
//! online model; the key is needed (S-3.2) and the cross-site check
//! applies (S-3.18).

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::request;
use gateway_fakes::llama::Control;
use serde_json::{Value, json};

use super::list_names::{assert_no_path, put_by_hand};
use super::tests::{finish, launch, setup, wait_for_list};

/// A GGUF header (version 3) with a Qwen3 architecture, a context length
/// and `template` as its built-in chat template.
fn with_template(template: &str) -> Vec<u8> {
    let mut kv = Vec::new();
    let mut count = 0u64;
    let mut text = |name: &str, value: &str| {
        count += 1;
        kv.extend(u64::try_from(name.len()).unwrap().to_le_bytes());
        kv.extend(name.as_bytes());
        kv.extend(8u32.to_le_bytes());
        kv.extend(u64::try_from(value.len()).unwrap().to_le_bytes());
        kv.extend(value.as_bytes());
    };
    text("general.architecture", "qwen3");
    text("tokenizer.chat_template", template);
    let mut out = b"GGUF".to_vec();
    out.extend(3u32.to_le_bytes());
    out.extend(0u64.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(kv);
    out
}

/// `GET /admin/model-chat-template` with `query` and `headers`: its status
/// and body.
fn ask(found: &Discovery, query: &str, headers: &[&str]) -> (u16, String) {
    let path = format!("/admin/model-chat-template{query}");
    let answer = request(found.port, "GET", &path, headers).unwrap();
    (answer.status, answer.text())
}

#[test]
fn s9_19_s9_11_s3_2_s3_18_a_model_s_built_in_chat_template_is_read_from_its_file() {
    let extra = "[[endpoint]]\nid = \"far\"\nbase_url = \"http://127.0.0.1:9/v1/\"\napi_key = \"k\"\n\n\
                 [[model]]\nname = \"far/chat\"\nupstream = \"x\"\ncontext = 8192\nendpoints = [\"far\"]\n\n\
                 [[alias]]\nname = \"talk\"\nmodel = \"Chat-Q4_K_M\"\n\n\
                 [[alias]]\nname = \"remote\"\nmodel = \"far/chat\"\n";
    let setup = setup(
        "s9_19_a_model_s_built_in_chat_template",
        &Control::default(),
        &[("tiny", "")],
        extra,
    );
    let template = "{%- for message in messages %}{{ message.content }}{%- endfor %}";
    put_by_hand(&setup.home, "Chat-Q4_K_M.gguf", &with_template(template));
    let big = "x".repeat(524_289);
    put_by_hand(&setup.home, "Big-Q4_K_M.gguf", &with_template(&big));
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["tiny", "far/chat", "remote"]);
    let bearer = found.bearer();
    let key: &[&str] = &[&bearer];
    // By public name and by alias, not loaded: the file's template.
    for given in ["Chat-Q4_K_M", "talk"] {
        let (status, text) = ask(&found, &format!("?model={given}"), key);
        assert_eq!(status, 200, "{text}");
        let body: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(body, json!({"model": given, "chat_template": template}));
        assert_no_path(&setup.home, &text);
    }
    // No template (a file that is not GGUF), one over 512 KiB, no local
    // model of that name, no forgiving name: null.
    for given in ["tiny", "Big-Q4_K_M", "nothing", "chat-q4_k_m"] {
        let (status, text) = ask(&found, &format!("?model={given}"), key);
        assert_eq!(status, 200, "{given}: {}", &text[..text.len().min(300)]);
        let body: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(body, json!({"model": given, "chat_template": null}));
    }
    // An online model, by name or alias.
    for given in ["far/chat", "remote"] {
        let (status, text) = ask(&found, &format!("?model={given}"), key);
        assert_eq!(status, 400, "{text}");
        assert!(text.contains("model_not_local"), "{text}");
        assert!(
            text.contains(&format!(
                "`{given}` is an online model; this route is only for local models"
            )),
            "{text}"
        );
    }
    // No `model`.
    for query in ["", "?model="] {
        let (status, text) = ask(&found, query, key);
        assert_eq!(status, 400, "{text}");
        assert!(text.contains("malformed_request"), "{text}");
        assert!(text.contains("`model` is required"), "{text}");
    }
    // Keyless callers need the key; another website is refused.
    let (status, _) = ask(&found, "?model=Chat-Q4_K_M", &[]);
    assert_eq!(status, 401);
    let (status, text) = ask(
        &found,
        "?model=Chat-Q4_K_M",
        &[&bearer, "Origin: http://evil.example"],
    );
    assert_eq!(status, 403, "{text}");
    assert!(text.contains("origin_not_allowed"), "{text}");
    finish(setup, gateway);
}
