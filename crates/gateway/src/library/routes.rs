//! The routes the library area signs up: `GET /admin/library` (S-9.7) and
//! `GET /admin/model-info?model=` (S-9.17), for this computer only (C-10.4,
//! S-3.4), with the key or the sign-in cookie (S-3.6). Only the sign-in
//! cookie sees paths (S-3.9).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use serde::Serialize;

use super::Row;
use crate::auth::query_value;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::{Access, Credential, ROUTES, Route};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static LIBRARY: Route = Route {
    method: "GET",
    pattern: "/admin/library",
    access: Access::ThisComputerKeyOrCookie,
    handler: library,
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static MODEL_INFO: Route = Route {
    method: "GET",
    pattern: "/admin/model-info",
    access: Access::ThisComputerKeyOrCookie,
    handler: model_info,
};

/// `GET /admin/library`'s body.
#[derive(Serialize)]
struct Listed {
    models: Vec<Row>,
}

/// `GET /admin/library`: every local model (S-9.7), read from the disk now.
fn library(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let paths = parts.extensions.get::<Credential>() == Some(&Credential::Cookie);
    Box::pin(async move {
        match Arc::clone(&gate.library).rows(paths).await {
            Ok(models) => json(
                StatusCode::OK,
                serde_json::to_vec(&Listed { models }).unwrap_or_default(),
            ),
            Err(reason) => failed(&format!("listing models failed: {reason}")),
        }
    })
}

/// `GET /admin/model-info?model=`: one local model's details (S-9.17).
fn model_info(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let given = query_value(parts.uri.query().unwrap_or_default(), "model")
        .filter(|model| !model.is_empty());
    Box::pin(async move {
        let Some(given) = given else {
            return ApiError::malformed("`model` is required").into_response();
        };
        match Arc::clone(&gate.library).details(given.clone()).await {
            Ok(Some(details)) => json(
                StatusCode::OK,
                serde_json::to_vec(&details).unwrap_or_default(),
            ),
            Err(reason) => failed(&format!("reading the model's details failed: {reason}")),
            Ok(None) => ApiError::new(
                StatusCode::NOT_FOUND,
                ErrorType::InvalidRequest,
                "model_not_found",
                format!("The model `{given}` does not exist."),
            )
            .into_response(),
        }
    })
}

/// 500 `blocking_task_failed` with `message`: the disk work failed (C-11.2;
/// never an empty answer in its place).
fn failed(message: &str) -> Response {
    tracing::error!("{message}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "blocking_task_failed",
        message,
    )
    .into_response()
}
