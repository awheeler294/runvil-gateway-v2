//! The route `http` itself signs up: `GET /health` (C-2.1).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use super::Gate;
use super::error::json;
use super::registry::{Access, ROUTES, Route, now};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static HEALTH: Route = Route {
    method: "GET",
    pattern: "/health",
    access: Access::Open,
    handler: health,
};

/// `GET /health`: `{"status":"ok"}` (C-2.1; the owner's sprint-1 answer).
fn health(_: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    now(json(StatusCode::OK, br#"{"status":"ok"}"#.to_vec()))
}
