//! Milestone 16.36 (feature 10, part d): one model, `GET /v1/models/{id}`
//! (S-9.6), and a repo's plain-name entry (S-9.22), from outside, with two
//! quants of a repo in a stand-in Hugging Face cache. While the preferred
//! quant is loaded the list also shows `org/repo` right after it, which
//! every caller may use, and Workshop's chat client accepts the list with
//! the plain name and an alias (C-5.2); one model answers the list's own
//! entry by exact name, alias or public name, and its two 404s otherwise,
//! with no forgiving names (S-9.11, S-3.2).

use gateway_conformance::GatewayCommand;
use gateway_conformance::discovery::{Discovery, start_live};
use gateway_conformance::http::{post, request};
use gateway_fakes::apps::HfCache;
use gateway_fakes::llama::Control;
use harness_gateway_client::fetch_model_catalog;
use serde_json::{Value, json};

use super::chat::chats;
use super::harness_client::{api_root, block_on};
use super::list_names::{assert_no_path, gguf, keyless_chat};
use super::tests::{finish, setup, wait_for_list};

const Q4: &str = "acme/Tiny-GGUF:Q4_K_M";
const Q8: &str = "acme/Tiny-GGUF:Q8_0";
const PLAIN: &str = "acme/Tiny-GGUF";

/// `GET /v1/models/<id>` with `headers`: its status and body.
fn one(found: &Discovery, id: &str, headers: &[&str]) -> (u16, String) {
    let answer = request(found.port, "GET", &format!("/v1/models/{id}"), headers).unwrap();
    (answer.status, answer.text())
}

/// The list's entry whose `id` is `id`.
fn listed(list: &Value, id: &str) -> Value {
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == id)
        .unwrap()
        .clone()
}

/// Loads `model` with the key.
fn load(found: &Discovery, model: &str) {
    let body = json!({ "model": model }).to_string();
    let answer = post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
}

#[test]
fn s9_6_s9_22_s9_4_s9_11_s3_2_c5_2_one_model_and_a_repo_s_plain_name() {
    let setup = setup(
        "s9_6_one_model_and_a_repo_s_plain_name",
        &Control::default(),
        &[],
        "[[alias]]\nname = \"tiny\"\nmodel = \"acme/Tiny-GGUF\"\n",
    );
    let cache = HfCache::new(&setup.home.root().join("hf-cache")).unwrap();
    cache
        .add(
            PLAIN,
            "1",
            &[
                ("Tiny-Q8_0.gguf", &gguf("qwen3", 7, 40_960, None)),
                ("Tiny-Q4_K_M.gguf", &gguf("qwen3", 15, 40_960, None)),
            ],
        )
        .unwrap();
    let command = GatewayCommand::new(&setup.home)
        .env("RUNVIL_LLAMA_SERVER", &setup.program)
        .env("HF_HUB_CACHE", cache.root());
    let (gateway, found) = start_live(&setup.home, command).unwrap();
    let bearer = found.bearer();
    let key: &[&str] = &[&bearer];
    // The preferred quant loaded: its plain name follows it, then the alias.
    load(&found, Q4);
    let list = wait_for_list(&found, &[Q4, PLAIN, "tiny"]);
    let mut copied = listed(&list, PLAIN);
    copied["id"] = json!(Q4);
    assert_eq!(copied, listed(&list, Q4), "a copy of its quant's entry");
    assert_eq!(listed(&list, PLAIN)["quant"], "Q4_K_M");
    assert_eq!(listed(&list, "tiny")["alias_for"], Q4);
    // Workshop's chat client accepts the list, one entry per id (C-5.2).
    let catalog = block_on(fetch_model_catalog(&api_root(&found), &found.api_key)).unwrap();
    let ids: Vec<&str> = catalog
        .models()
        .iter()
        .map(|model| model.id().name())
        .collect();
    assert_eq!(ids, [Q4, PLAIN, "tiny"]);
    // Every caller may chat by the plain name.
    let (status, text) = keyless_chat(&found, PLAIN);
    assert_eq!(status, 200, "{text}");
    let sent: Value = serde_json::from_str(&chats(&setup).last().unwrap().body).unwrap();
    assert_eq!(sent["model"], Q4, "{sent}");
    // One model: the list's own entry, with the key or without.
    for headers in [key, &[]] {
        for (id, shown) in [
            (Q4, Q4),
            (PLAIN, PLAIN),
            ("TINY", "tiny"),
            ("acme%2FTiny-GGUF%3AQ4_K_M", Q4),
            ("acme/Tiny-GGUF/", PLAIN),
        ] {
            let (status, text) = one(&found, id, headers);
            assert_eq!(status, 200, "{id}: {text}");
            let entry: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(entry, listed(&list, shown), "{id}");
            assert_no_path(&setup.home, &text);
        }
    }
    // Another quant loaded in its place: no plain-name entry, nor the
    // alias's; both are known but not ready now.
    load(&found, Q8);
    let list = wait_for_list(&found, &[Q8]);
    assert_eq!(listed(&list, Q8)["quant"], "Q8_0");
    for headers in [key, &[]] {
        let (status, text) = one(&found, Q8, headers);
        assert_eq!(status, 200, "{text}");
        for id in [PLAIN, Q4, "tiny"] {
            let (status, text) = one(&found, id, headers);
            assert_eq!(status, 404, "{id}: {text}");
            assert!(text.contains("invalid_request_error"), "{text}");
            assert!(text.contains("model_not_found"), "{text}");
            assert!(
                text.contains(&format!("The model `{id}` is not ready to answer now.")),
                "{text}"
            );
        }
        // No forgiving names on this route, even with the key.
        for id in ["acme/tiny-gguf:q8_0", "Tiny-GGUF", "nothing/here"] {
            let (status, text) = one(&found, id, headers);
            assert_eq!(status, 404, "{id}: {text}");
            assert!(
                text.contains(&format!("The model `{id}` does not exist.")),
                "{text}"
            );
        }
    }
    finish(setup, gateway);
}
