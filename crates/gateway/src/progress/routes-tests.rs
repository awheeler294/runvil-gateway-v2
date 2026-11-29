use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{ConnectInfo, Request};
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::http::tests::{call, gate};

#[tokio::test]
async fn s4_14_c7_2_status_gives_the_version_beside_the_contract_s_fields() {
    let gate = Arc::new(gate(true));
    let mut request = Request::get("/admin/status")
        .header("host", "127.0.0.1:8081")
        .header("authorization", "Bearer the-key")
        .body(Body::empty())
        .unwrap();
    let peer: SocketAddr = "127.0.0.1:50000".parse().unwrap();
    request.extensions_mut().insert(ConnectInfo(peer));
    let answer = call(&gate, request).await;
    assert_eq!(answer.status(), StatusCode::OK);
    let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
        .await
        .unwrap();
    let status: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(status["version"], json!(env!("CARGO_PKG_VERSION")));
    assert_eq!(status["profile"], Value::Null);
    assert_eq!(status["progress"], json!({"busy": false, "text": ""}));
    assert_eq!(status["models"], json!([]));
    assert_eq!(status["loading_models"], json!([]));
}

#[test]
fn e2_2_the_status_example_names_a_version() {
    let example: Value = serde_json::from_str(include_str!("examples/get_status.json")).unwrap();
    assert!(example["version"].is_string());
}
