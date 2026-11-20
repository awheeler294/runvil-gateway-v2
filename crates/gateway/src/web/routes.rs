//! The routes the page's area signs up (C-8.1, S-3.13): `GET /config`
//! (a redirect to `/config/`), `GET /config/` (the page) and
//! `GET /config/{*rest}` (its other files). All three are for this
//! computer only, and a program on it needs no key (S-3.2, C-10.2).

use std::sync::Arc;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use crate::http::Gate;
use crate::http::registry::{Access, Params, ROUTES, Route, now};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static CONFIG: Route = Route {
    method: "GET",
    pattern: "/config",
    access: Access::ThisComputerNoKey,
    handler: config,
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PAGE: Route = Route {
    method: "GET",
    pattern: "/config/",
    access: Access::ThisComputerNoKey,
    handler: page,
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PAGE_FILE: Route = Route {
    method: "GET",
    pattern: "/config/{*rest}",
    access: Access::ThisComputerNoKey,
    handler: page_file,
};

/// `GET /config`: `302 Found` to `/config/` (C-8.1).
fn config(_: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    now(super::found("/config/"))
}

/// `GET /config/`: the page, with S-3.13's headers.
fn page(_: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    now(super::answer(super::INDEX))
}

/// `GET /config/<file>`: one of the page's files, or 404.
fn page_file(_: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let rest = request
            .extensions()
            .get::<Params>()
            .and_then(|params| params.get("rest"))
            .unwrap_or_default();
        super::answer(rest)
    })
}
