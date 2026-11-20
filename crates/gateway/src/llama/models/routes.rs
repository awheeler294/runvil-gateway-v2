//! The route the local models sign up: `GET /v1/models`.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use crate::http::Gate;
use crate::http::error::json;
use crate::http::registry::{Access, ROUTES, Route};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static MODELS: Route = Route {
    method: "GET",
    pattern: "/v1/models",
    access: Access::KeyOrCookie,
    handler: models,
};

/// `GET /v1/models`: the models that can answer now (C-5.1, S-9.1).
fn models(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { json(StatusCode::OK, gate.models.list_body()) })
}
