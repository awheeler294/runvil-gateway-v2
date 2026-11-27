use axum::http::StatusCode;
use serde_json::{Map, Value, json};

use super::upstream::{own_error, read_bounded};
use super::{choose, named_as, ready};
use crate::llama::models::{Fields, FileFacts, Listing, Models, State, Upstream};
use crate::llama::template::Thinking;

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => panic!("not an object: {other}"),
    }
}

fn upstream() -> Upstream {
    Upstream {
        port: 1,
        key: "k".to_owned(),
        template: None,
    }
}

fn listing() -> Listing {
    Listing {
        context: Some(4096),
        thinking: Thinking::Never,
        own_limit: None,
        fields: Fields::default(),
        file: FileFacts::default(),
    }
}

/// The status, code and message of an error, and whether it has
/// `Retry-After: 5`.
fn parts(error: crate::http::error::ApiError) -> (u16, String, String, bool) {
    let status = error.status().as_u16();
    let object = error.object();
    let retry = error
        .into_response()
        .headers()
        .get("retry-after")
        .is_some_and(|value| value == "5");
    (
        status,
        object["code"].as_str().unwrap().to_owned(),
        object["message"].as_str().unwrap().to_owned(),
        retry,
    )
}

#[test]
fn s10_3_s18_34_a_known_model_that_is_not_ready_answers_503_with_retry_after() {
    let models = Models::new(["m".to_owned()], 0);
    models.try_begin("m", State::Downloading);
    assert_eq!(
        parts(ready(&models, "m").unwrap_err()),
        (
            503,
            "model_provisioning".to_owned(),
            "model is downloading: m".to_owned(),
            true
        )
    );
    models.download_progress("m", 999, 2000);
    assert_eq!(
        parts(ready(&models, "m").unwrap_err()).2,
        "model is downloading: m (49% done)"
    );
    models.loading("m");
    assert_eq!(
        parts(ready(&models, "m").unwrap_err()),
        (
            503,
            "model_loading".to_owned(),
            "model is loading: m".to_owned(),
            true
        )
    );
    models.failed("m", "broken");
    let (status, code, message, retry) = parts(ready(&models, "m").unwrap_err());
    assert_eq!(
        (status, code.as_str(), retry),
        (503, "model_not_loaded", true)
    );
    assert!(
        message.starts_with("The model `m` is not loaded"),
        "{message}"
    );
    models.ready("m", listing(), upstream());
    assert_eq!(ready(&models, "m").unwrap(), (upstream(), None));
}

#[test]
fn s5_13_s9_2_a_ready_model_s_own_parallel_tool_calls_goes_with_it() {
    // The entry's own value, as listed now: an apply changes it (S-11.1).
    let models = Models::new(["m".to_owned()], 0);
    let mut told = listing();
    told.fields.parallel_tool_calls = Some(false);
    models.ready("m", told, upstream());
    assert_eq!(ready(&models, "m").unwrap(), (upstream(), Some(false)));
    let entry = crate::settings::LocalModel {
        name: "m".to_owned(),
        parallel_tool_calls: Some(true),
        ..crate::settings::LocalModel::default()
    };
    models.refresh_listing("m", &entry);
    assert_eq!(ready(&models, "m").unwrap(), (upstream(), Some(true)));
    models.refresh_listing("m", &crate::settings::LocalModel::default());
    assert_eq!(ready(&models, "m").unwrap(), (upstream(), None));
}

#[test]
fn s4_1_the_model_is_named_exactly_and_unknown_names_are_not_found() {
    let models = Models::new(["Qwen".to_owned(), "other".to_owned()], 0);
    assert_eq!(
        choose(&models, &[], &object(json!({"model": "Qwen"}))).unwrap(),
        "Qwen"
    );
    let (status, code, message, _) =
        parts(choose(&models, &[], &object(json!({"model": "qwen"}))).unwrap_err());
    assert_eq!(
        (status, code.as_str(), message.as_str()),
        (404, "model_not_found", "The model `qwen` does not exist.")
    );
    let (status, code, message, _) =
        parts(choose(&models, &[], &object(json!({"model": 5}))).unwrap_err());
    assert_eq!(
        (status, code.as_str(), message.as_str()),
        (400, "malformed_request", "`model` must be a string")
    );
    // No model: the only one known, else the only one running.
    let (status, _, message, _) = parts(choose(&models, &[], &object(json!({}))).unwrap_err());
    assert_eq!(status, 400);
    assert!(message.starts_with("No model loaded."), "{message}");
    models.ready("other", listing(), upstream());
    assert_eq!(
        choose(&models, &[], &object(json!({"model": null}))).unwrap(),
        "other"
    );
    models.ready("Qwen", listing(), upstream());
    let (_, _, message, _) = parts(choose(&models, &[], &object(json!({}))).unwrap_err());
    assert_eq!(
        message,
        "`model` is required when more than one model is loaded"
    );
    let alone = Models::new(["only".to_owned()], 0);
    assert_eq!(choose(&alone, &[], &object(json!({}))).unwrap(), "only");
}

#[test]
fn s9_9_s9_10_s4_1_a_chat_reaches_a_file_by_its_public_name_and_its_server_gets_its_own_name() {
    let file = "C:/Users/me/.runvil/models/Hand-Q4_K_M.gguf";
    let models = Models::new(["entry".to_owned()], 0);
    models.ready(file, listing(), upstream());
    let order = ["entry".to_owned(), file.to_owned()];
    // The name the list shows reaches the model, which is then served by
    // its own name.
    assert_eq!(
        choose(&models, &order, &object(json!({"model": "Hand-Q4_K_M"}))).unwrap(),
        file
    );
    assert_eq!(
        choose(&models, &order, &object(json!({"model": file}))).unwrap(),
        file
    );
    let (status, code, _, _) =
        parts(choose(&models, &order, &object(json!({"model": "hand-q4_k_m"}))).unwrap_err());
    assert_eq!((status, code.as_str()), (404, "model_not_found"));
}

#[test]
fn s3_9_s9_9_a_chat_error_names_a_file_by_its_public_name_and_shows_no_path() {
    let file = r"C:\Users\someone\.runvil\models\Hand-Q4_K_M.gguf";
    let models = Models::new(Vec::<String>::new(), 0);
    models.loading(file);
    let loading = named_as(ready(&models, file).unwrap_err(), file);
    models.failed(file, &format!("model \"{file}\": file not found: {file}"));
    let failed = named_as(ready(&models, file).unwrap_err(), file);
    for error in [loading, failed] {
        let (status, _, message, _) = parts(error);
        assert_eq!(status, 503);
        assert!(message.contains("Hand-Q4_K_M"), "{message}");
        assert!(!message.contains("someone"), "{message}");
        assert!(!message.contains(".gguf"), "{message}");
    }
    // A model with an ordinary name keeps its error as it is.
    let models = Models::new(["m".to_owned()], 0);
    models.loading("m");
    let (_, _, message, _) = parts(named_as(ready(&models, "m").unwrap_err(), "m"));
    assert_eq!(message, "model is loading: m");
}

#[test]
fn s4_18_the_model_servers_error_keeps_its_status_and_message() {
    let cases = [
        (
            400,
            r#"{"error":{"code":400,"message":"the request exceeds the available context size","type":"exceed_context_size_error"}}"#,
            "invalid_request_error",
            "upstream_client_error",
            "the request exceeds the available context size",
        ),
        (
            401,
            r#"{"error":{"message":"Invalid API Key"}}"#,
            "authentication_error",
            "upstream_client_error",
            "Invalid API Key",
        ),
        (
            403,
            "forbidden",
            "authentication_error",
            "upstream_client_error",
            "forbidden",
        ),
        (
            429,
            r#"{"error":{"message":"quota spent"}}"#,
            "rate_limit_error",
            "upstream_rate_limited",
            "quota spent",
        ),
        (
            500,
            "line one\nline two\r\nthree",
            "server_error",
            "upstream_error",
            "line one line two three",
        ),
        (
            503,
            r#"{"error":{"code":503,"message":"Loading model","type":"unavailable_error"}}"#,
            "server_error",
            "upstream_error",
            "Loading model",
        ),
        (
            404,
            r#"{"error":"not an object"}"#,
            "invalid_request_error",
            "upstream_client_error",
            r#"{"error":"not an object"}"#,
        ),
    ];
    for (status, body, kind, code, message) in cases {
        let error = own_error(StatusCode::from_u16(status).unwrap(), body.as_bytes());
        assert_eq!(error.status().as_u16(), status, "{body}");
        assert_eq!(
            error.object(),
            json!({"message": message, "type": kind, "code": code}),
            "{body}"
        );
    }
    let long = "x".repeat(5000);
    let error = own_error(StatusCode::BAD_REQUEST, long.as_bytes());
    assert_eq!(error.object()["message"].as_str().unwrap().len(), 4096);
}

#[test]
fn s10_3_a_start_up_model_waiting_its_turn_is_loading_and_a_failed_one_not_loaded() {
    let models = Models::new(["m".to_owned()], 0);
    models.waiting_for_start_up(&["m".to_owned()]);
    let (status, code, message, retry) = parts(ready(&models, "m").unwrap_err());
    assert_eq!(
        (status, code.as_str(), message.as_str(), retry),
        (503, "model_loading", "model is loading: m", true)
    );
    models.failed("m", "gone");
    assert_eq!(
        parts(ready(&models, "m").unwrap_err()).1,
        "model_not_loaded"
    );
}

#[tokio::test]
async fn s4_18_a_model_servers_error_answer_is_read_only_up_to_64_kib() {
    let big = vec![b'x'; 300_000];
    let reply = reqwest::Response::from(
        axum::http::Response::builder()
            .status(500)
            .body(reqwest::Body::from(big))
            .unwrap(),
    );
    let read = read_bounded(reply, 64 * 1024).await.unwrap();
    assert_eq!(read.len(), 64 * 1024);
    let small = reqwest::Response::from(
        axum::http::Response::builder()
            .status(400)
            .body(reqwest::Body::from(&b"short"[..]))
            .unwrap(),
    );
    assert_eq!(read_bounded(small, 64 * 1024).await.unwrap(), b"short");
}
