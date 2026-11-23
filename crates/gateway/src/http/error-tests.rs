use axum::http::StatusCode;

use super::{ApiError, ErrorItem, ErrorType};

/// The JSON body of `error`'s answer.
async fn body(error: ApiError) -> serde_json::Value {
    let bytes = axum::body::to_bytes(error.into_response().into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn e1_5_a_refusal_lists_its_problems_beside_the_contract_fields() {
    let error = ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorType::InvalidRequest,
        "config_write_rejected",
        "two problems",
    )
    .with_errors(vec![
        ErrorItem::new("/config/local/max_queue".to_owned(), "a".to_owned(), None),
        ErrorItem::new(String::new(), "b".to_owned(), Some("Do this.")),
    ]);
    assert_eq!(
        body(error).await,
        serde_json::json!({"error": {
            "message": "two problems",
            "type": "invalid_request_error",
            "code": "config_write_rejected",
            "errors": [
                {"pointer": "/config/local/max_queue", "message": "a", "hint": null},
                {"pointer": "", "message": "b", "hint": "Do this."}
            ]
        }})
    );
}

#[tokio::test]
async fn e1_5_structured_adds_the_request_as_a_whole_and_keeps_a_list() {
    let error = ApiError::malformed("the body is not JSON").structured();
    assert_eq!(
        body(error.clone()).await["error"]["errors"],
        serde_json::json!([{"pointer": "", "message": "the body is not JSON", "hint": null}])
    );
    assert_eq!(error.object()["errors"][0]["pointer"], "");
    let kept = ApiError::malformed("m")
        .with_errors(vec![ErrorItem::new("/x".to_owned(), "m".to_owned(), None)])
        .structured();
    assert_eq!(body(kept).await["error"]["errors"][0]["pointer"], "/x");
    // Other routes' refusals keep the contract's envelope alone (C-11.1).
    assert!(
        body(ApiError::route_not_found()).await["error"]
            .get("errors")
            .is_none()
    );
}
