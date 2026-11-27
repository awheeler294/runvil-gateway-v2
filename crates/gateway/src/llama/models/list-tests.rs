use serde_json::{Value, json};

use super::super::{FileFacts, Listing, Models, State, Upstream};
use crate::llama::models::Fields;
use crate::llama::template::Thinking;
use crate::settings::online::OnlineModel;

/// A file found on disk, named by its location (S-9.8).
const FILE_A: &str = "C:\\Users\\me\\.runvil\\models\\Qwen3-8B-Q4_K_M.gguf";
/// Another file with the same public name, elsewhere.
const FILE_B: &str = "D:/scan/Qwen3-8B-Q4_K_M.GGUF";

fn listing(file: FileFacts) -> Listing {
    Listing {
        context: Some(4096),
        thinking: Thinking::Switchable,
        own_limit: None,
        fields: Fields::default(),
        file,
    }
}

fn upstream() -> Upstream {
    Upstream {
        port: 4321,
        key: "server-key".to_owned(),
        template: None,
    }
}

/// `models` with each of `names` ready.
fn ready(models: &Models, names: &[&str]) {
    for name in names {
        models.ready(name, listing(FileFacts::default()), upstream());
    }
}

fn ids(body: &[u8]) -> Vec<String> {
    let list: Value = serde_json::from_slice(body).unwrap();
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap().to_owned())
        .collect()
}

fn online(name: &str) -> OnlineModel {
    OnlineModel {
        name: name.to_owned(),
        kind: "chat".to_owned(),
        description: String::new(),
        context: Some(8192),
        thinking: "never".to_owned(),
        upstream: name.to_owned(),
        endpoint: "e".to_owned(),
        capabilities: serde_json::Map::new(),
    }
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn s9_2_s9_9_a_model_named_by_its_location_is_listed_by_its_public_name() {
    let models = Models::new(["entry".to_owned()], 0);
    ready(&models, &["entry", FILE_A]);
    let order = strings(&["entry", FILE_A]);
    let body = models.list_with(&[], &order).unwrap();
    assert_eq!(ids(&body), ["entry", "Qwen3-8B-Q4_K_M"]);
    let text = String::from_utf8(body).unwrap();
    assert!(!text.contains("models"), "no path: {text}");
    // `/admin/status`'s `models` follows the list (S-10.24).
    assert_eq!(models.listed_ids(&order, &[]), ["entry", "Qwen3-8B-Q4_K_M"]);
}

#[test]
fn s9_1_the_entries_come_first_then_the_other_local_models_in_the_librarys_order() {
    // Loaded in another order than the library's.
    let models = Models::new(["second".to_owned(), "first".to_owned()], 0);
    ready(
        &models,
        &["z/found:Q8_0", "first", "a/found:Q4_0", "second"],
    );
    let order = strings(&["second", "first", "a/found:Q4_0", "z/found:Q8_0"]);
    let body = models.list_with(&[], &order).unwrap();
    assert_eq!(
        ids(&body),
        ["second", "first", "a/found:Q4_0", "z/found:Q8_0"]
    );
    // A model the library's last list does not hold yet comes last, in
    // the order it loaded.
    let body = models
        .list_with(&[], &strings(&["second", "first"]))
        .unwrap();
    assert_eq!(
        ids(&body),
        ["second", "first", "z/found:Q8_0", "a/found:Q4_0"]
    );
}

#[test]
fn s9_4_s9_9_one_entry_per_id_the_one_a_request_reaches() {
    // Two ready files with one public name: the first in the library's
    // order stays, in its own place.
    let models = Models::new(Vec::<String>::new(), 0);
    ready(&models, &[FILE_B, "other", FILE_A]);
    let order = strings(&[FILE_A, "other", FILE_B]);
    let body = models.list_with(&[], &order).unwrap();
    assert_eq!(ids(&body), ["Qwen3-8B-Q4_K_M", "other"]);
    assert_eq!(
        models.reached("Qwen3-8B-Q4_K_M", &order).as_deref(),
        Some(FILE_A)
    );
    // A model whose own name is that text wins, even when it is not
    // listed (not loaded): requests naming the text reach it.
    let models = Models::new(["Qwen3-8B-Q4_K_M".to_owned()], 0);
    ready(&models, &[FILE_A]);
    let order = strings(&["Qwen3-8B-Q4_K_M", FILE_A]);
    let body = models.list_with(&[], &order).unwrap();
    assert_eq!(ids(&body), Vec::<String>::new());
    assert_eq!(
        models.reached("Qwen3-8B-Q4_K_M", &order).as_deref(),
        Some("Qwen3-8B-Q4_K_M")
    );
    // So does a model the library knows by that name but never loaded.
    let models = Models::new(Vec::<String>::new(), 0);
    ready(&models, &[FILE_A]);
    let order = strings(&["Qwen3-8B-Q4_K_M", FILE_A]);
    assert!(ids(&models.list_with(&[], &order).unwrap()).is_empty());
    assert_eq!(models.reached("Qwen3-8B-Q4_K_M", &order), None);
    // And an online model of that name.
    let models = Models::new(Vec::<String>::new(), 0);
    ready(&models, &[FILE_A]);
    let order = strings(&[FILE_A]);
    let online = [online("Qwen3-8B-Q4_K_M")];
    let body = models.list_with(&online, &order).unwrap();
    assert_eq!(ids(&body), ["Qwen3-8B-Q4_K_M"]);
    let list: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(list["data"][0]["owned_by"], "e", "the online model's entry");
    assert!(models.listed_ids(&order, &online).is_empty());
}

#[test]
fn s9_9_s9_10_a_request_reaches_a_file_by_its_public_name_the_loaded_one_first() {
    let models = Models::new(Vec::<String>::new(), 0);
    let order = strings(&[FILE_A, FILE_B]);
    // Known (loaded once) but neither ready: the first in the library's
    // order.
    models.loading(FILE_B);
    models.loading(FILE_A);
    models.failed(FILE_A, "it broke");
    models.failed(FILE_B, "it broke");
    assert_eq!(
        models.reached("Qwen3-8B-Q4_K_M", &order).as_deref(),
        Some(FILE_A)
    );
    // The ready one wins.
    ready(&models, &[FILE_B]);
    assert_eq!(
        models.reached("Qwen3-8B-Q4_K_M", &order).as_deref(),
        Some(FILE_B)
    );
    // Exact names first; other letter case is no public name; a name no
    // model has reaches none.
    assert_eq!(models.reached(FILE_A, &order).as_deref(), Some(FILE_A));
    assert_eq!(models.reached("qwen3-8b-q4_k_m", &order), None);
    assert_eq!(models.reached("nothing", &order), None);
    // A model that is not named by its location has no other name.
    let models = Models::new(["org/repo:Q4_0".to_owned()], 0);
    assert_eq!(models.reached("repo", &strings(&["org/repo:Q4_0"])), None);
}

#[test]
fn s9_2_s9_16_quant_and_native_context_come_after_the_contracts_fields_when_known() {
    let models = Models::new(["known".to_owned(), "unknown".to_owned()], 7);
    models.ready(
        "known",
        listing(FileFacts {
            embedding: false,
            quant: Some("Q4_K_M".to_owned()),
            native_context: Some(40_960),
        }),
        upstream(),
    );
    ready(&models, &["unknown"]);
    let body = models
        .list_with(&[], &strings(&["known", "unknown"]))
        .unwrap();
    let text = String::from_utf8(body).unwrap();
    assert!(
        text.contains(r#"{"id":"known","object":"model","created":7,"owned_by":"runvil-gateway","kind":"chat","description":"","context":4096,"thinking":"switchable","images":false,"parallel_tool_calls":true,"quant":"Q4_K_M","native_context":40960}"#),
        "{text}"
    );
    assert!(
        text.contains(r#""id":"unknown","object":"model","created":7,"owned_by":"runvil-gateway","kind":"chat","description":"","context":4096,"thinking":"switchable","images":false,"parallel_tool_calls":true}"#),
        "left out when not known: {text}"
    );
}

#[test]
fn s9_5_quant_and_native_context_are_left_out_of_a_big_list() {
    let names: Vec<String> = (0..300).map(|n| format!("{n:0>200}")).collect();
    let models = Models::new(names.clone(), 5);
    for name in &names {
        let file = FileFacts {
            embedding: false,
            quant: Some("Q8_0".to_owned()),
            native_context: Some(4096),
        };
        models.ready(name, listing(file), upstream());
    }
    let list: Value = serde_json::from_slice(&models.list_with(&[], &names).unwrap()).unwrap();
    assert!(list["data"][0].get("quant").is_none());
    assert!(list["data"][0].get("native_context").is_none());
}

#[tokio::test]
async fn s9_1_a_list_that_cannot_be_built_is_500_blocking_task_failed() {
    let response = super::super::routes::answer(Err("the states could not be read".to_owned()));
    assert_eq!(response.status(), 500);
    let body = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        body["error"],
        json!({
            "message": "listing models failed: the states could not be read",
            "type": "server_error",
            "code": "blocking_task_failed",
        })
    );
    // Never an empty body in its place; a built list answers 200.
    let response = super::super::routes::answer(Ok(b"{}".to_vec()));
    assert_eq!(response.status(), 200);
}

#[test]
fn s9_2_s6_21_a_model_found_to_be_an_embedding_model_by_its_file_is_listed_so() {
    let models = Models::new(["vectors".to_owned(), "told".to_owned()], 0);
    let file = FileFacts {
        embedding: true,
        quant: None,
        native_context: None,
    };
    let fields = Fields::of(&crate::settings::LocalModel::default(), file.embedding);
    let thinking = Thinking::of(fields.kind, None, Some("{{ enable_thinking }}"));
    models.ready(
        "vectors",
        Listing {
            context: Some(2048),
            thinking,
            own_limit: None,
            fields,
            file: file.clone(),
        },
        upstream(),
    );
    // An entry's own `kind` comes first.
    let told = crate::settings::LocalModel {
        kind: Some("chat".to_owned()),
        ..crate::settings::LocalModel::default()
    };
    let fields = Fields::of(&told, file.embedding);
    models.ready(
        "told",
        Listing {
            context: Some(2048),
            thinking: Thinking::of(fields.kind, None, None),
            own_limit: None,
            fields,
            file,
        },
        upstream(),
    );
    let list: Value = serde_json::from_slice(
        &models
            .list_with(&[], &strings(&["vectors", "told"]))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(list["data"][0]["kind"], "embedding");
    assert_eq!(list["data"][0]["thinking"], "never");
    assert_eq!(list["data"][0]["parallel_tool_calls"], false);
    assert_eq!(list["data"][1]["kind"], "chat");
    assert!(
        models
            .find("vectors")
            .is_some_and(|found| found.state == State::Ready)
    );
}
