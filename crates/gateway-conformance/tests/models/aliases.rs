//! Milestone 16.34 (feature 10, part b): aliases and the name matcher,
//! from outside. A chat naming an alias (any letter case, spaces around)
//! reaches its model, whose model server gets the model's own name, and the
//! log says which model the name matched (S-9.10); the list holds the
//! alias's entry, a copy of its model's with `alias_for` (S-9.4), which
//! Workshop's chat client accepts (C-5.2); an alias whose model matches
//! nothing is 404 naming that model; model details take an alias, the load
//! routes do not (S-9.11); aliases take effect at apply (S-9.12); a model
//! found on disk and never loaded answers 503, not 404 (S-4.1, S-10.3).

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::post;
use gateway_fakes::llama::Control;
use harness_gateway_client::fetch_model_catalog;
use serde_json::{Value, json};

use super::applied::{revised, send};
use super::chat::chats;
use super::harness_client::{api_root, block_on};
use super::list_names::{assert_no_path, gguf, keyless_chat, put_by_hand};
use super::tests::{finish, get, launch, setup, wait_for_list, wait_for_log};

/// A chat with the key naming `model`: its status and body.
fn chat(found: &Discovery, model: &str) -> (u16, String) {
    let body = json!({"model": model, "messages": [{"role": "user", "content": "hi"}]});
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &body.to_string(),
    )
    .unwrap();
    (answer.status, answer.text())
}

#[test]
fn s9_12_s9_10_s9_4_s9_11_s9_17_c5_2_a_chat_naming_an_alias_reaches_its_model_and_the_list_shows_it()
 {
    let aliases = "[[alias]]\nname = \"my-model\"\nmodel = \"tiny\"\n\n\
                   [[alias]]\nname = \"ghost\"\nmodel = \"nowhere\"\n";
    let setup = setup(
        "s9_12_a_chat_naming_an_alias",
        &Control::default(),
        &[("tiny", "")],
        aliases,
    );
    let (gateway, found) = launch(&setup);
    let list = wait_for_list(&found, &["tiny", "my-model"]);
    let model = &list["data"][0];
    let mut copied = list["data"][1].clone();
    assert_eq!(copied["alias_for"], "tiny", "{copied}");
    let object = copied.as_object_mut().unwrap();
    object.remove("alias_for");
    object.insert("id".to_owned(), json!("tiny"));
    assert_eq!(&copied, model, "a copy of its model's entry");
    // Workshop's chat client accepts the list, one entry per id.
    let catalog = block_on(fetch_model_catalog(&api_root(&found), &found.api_key)).unwrap();
    let ids: Vec<&str> = catalog
        .models()
        .iter()
        .map(|model| model.id().name())
        .collect();
    assert_eq!(ids, ["tiny", "my-model"]);
    // A chat by the alias, any letter case, with the key or without.
    let (status, text) = chat(&found, " My-Model ");
    assert_eq!(status, 200, "{text}");
    let (status, text) = keyless_chat(&found, "MY-MODEL");
    assert_eq!(status, 200, "{text}");
    let sent: Vec<Value> = chats(&setup)
        .iter()
        .map(|request| serde_json::from_str::<Value>(&request.body).unwrap()["model"].clone())
        .collect();
    assert_eq!(sent, [json!("tiny"), json!("tiny")], "the model's own name");
    wait_for_log(&setup.home, "model \" My-Model \" matched model \"tiny\"");
    // An alias whose model matches nothing.
    let (status, text) = chat(&found, "ghost");
    assert_eq!(status, 404, "{text}");
    assert!(
        text.contains("The model `nowhere` does not exist."),
        "{text}"
    );
    // Model details take an alias; the load routes do not.
    let details = get(&found, "/admin/model-info?model=my-model");
    assert_eq!(details["model"], "my-model", "{details}");
    assert_eq!(details["name"], "tiny", "{details}");
    let body = json!({"model": "my-model"}).to_string();
    let answer = post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 404, "{}", answer.text());
    finish(setup, gateway);
}

#[test]
fn s9_12_s2_26_an_alias_takes_effect_at_apply() {
    let setup = setup(
        "s9_12_an_alias_takes_effect_at_apply",
        &Control::default(),
        &[("tiny", "")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["tiny"]);
    let (status, _) = chat(&found, "talk");
    assert_eq!(status, 404);
    let alias = json!({"name": "talk", "model": "tiny"}).to_string();
    let staged = send(&found, "POST", &revised(&found, "/admin/aliases"), &alias);
    assert_eq!(staged.status, 201, "{}", staged.text());
    // Staged only: not in effect yet.
    let (status, _) = chat(&found, "talk");
    assert_eq!(status, 404);
    let applied = send(&found, "POST", &revised(&found, "/admin/config-apply"), "");
    assert_eq!(applied.status, 200, "{}", applied.text());
    wait_for_list(&found, &["tiny", "talk"]);
    let (status, text) = chat(&found, "talk");
    assert_eq!(status, 200, "{text}");
    finish(setup, gateway);
}

#[test]
fn s4_1_s10_3_s3_9_a_model_found_on_disk_and_never_loaded_answers_503_not_404() {
    let setup = setup(
        "s4_1_a_model_found_on_disk_never_loaded",
        &Control::default(),
        &[("tiny", "")],
        "[[alias]]\nname = \"hand\"\nmodel = \"Hand-Q4_K_M\"\n",
    );
    put_by_hand(
        &setup.home,
        "Hand-Q4_K_M.gguf",
        &gguf("qwen3", 15, 40_960, None),
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["tiny"]);
    // The library has looked at the disk.
    let library = get(&found, "/admin/library");
    assert!(library.to_string().contains("Hand-Q4_K_M"), "{library}");
    for name in ["Hand-Q4_K_M", "hand"] {
        let (status, text) = keyless_chat(&found, name);
        assert_eq!(status, 503, "{name}: {text}");
        assert!(text.contains("model_not_loaded"), "{text}");
        assert!(text.contains("`Hand-Q4_K_M`"), "{text}");
        assert_no_path(&setup.home, &text);
    }
    finish(setup, gateway);
}

#[test]
fn s9_17_s9_10_s9_4_model_details_by_alias_refuse_an_online_model_and_name_a_missing_one() {
    let extra = "[[endpoint]]\nid = \"far\"\nbase_url = \"http://127.0.0.1:9/v1/\"\napi_key = \"k\"\n\n\
                 [[model]]\nname = \"far/chat\"\nupstream = \"x\"\ncontext = 8192\nendpoints = [\"far\"]\n\n\
                 [[alias]]\nname = \"remote\"\nmodel = \"far/chat\"\n\n\
                 [[alias]]\nname = \"ghost\"\nmodel = \"nowhere\"\n";
    let setup = setup(
        "s9_17_model_details_by_alias",
        &Control::default(),
        &[("tiny", "")],
        extra,
    );
    let (gateway, found) = launch(&setup);
    let list = wait_for_list(&found, &["tiny", "far/chat", "remote"]);
    assert_eq!(list["data"][2]["alias_for"], "far/chat", "{list}");
    let ask = |model: &str| {
        let path = format!("/admin/model-info?model={model}");
        let answer =
            gateway_conformance::http::request(found.port, "GET", &path, &[&found.bearer()])
                .unwrap();
        (answer.status, answer.text())
    };
    let (status, text) = ask("remote");
    assert_eq!(status, 400, "{text}");
    assert!(text.contains("model_not_local"), "{text}");
    let (status, text) = ask("ghost");
    assert_eq!(status, 404, "{text}");
    assert!(
        text.contains("The model `nowhere` does not exist."),
        "{text}"
    );
    finish(setup, gateway);
}
