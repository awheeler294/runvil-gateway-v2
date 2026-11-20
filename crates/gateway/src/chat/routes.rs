//! The route the chat area signs up: `POST /v1/chat/completions`.

use std::sync::Arc;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use crate::http::Gate;
use crate::http::registry::{Access, ROUTES, Route};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static COMPLETIONS: Route = Route {
    method: "POST",
    pattern: "/v1/chat/completions",
    access: Access::KeyOrCookie,
    handler: completions,
};

/// `POST /v1/chat/completions`: reads the body and relays it to a model
/// server ([`super::completions`]).
fn completions(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::completions(&gate, request).await })
}
