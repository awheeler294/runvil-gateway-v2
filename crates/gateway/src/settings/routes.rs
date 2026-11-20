//! The route the settings area signs up: `GET /admin/profiles` (C-7.1).
//! The MVP always serves the profile `default` (PLAN.md, the conductor's
//! sprint-1 choice).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use serde::Serialize;

use super::PROFILE;
use crate::http::Gate;
use crate::http::error::json;
use crate::http::registry::{Access, ROUTES, Route, now};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PROFILES: Route = Route {
    method: "GET",
    pattern: "/admin/profiles",
    access: Access::KeyOrCookie,
    handler: profiles,
};

/// `GET /admin/profiles`'s body (C-7.1).
#[derive(Serialize)]
struct Profiles {
    profiles: [&'static str; 1],
}

/// `GET /admin/profiles`: every profile, in order (C-7.1).
fn profiles(_: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    let body = Profiles {
        profiles: [PROFILE],
    };
    now(json(
        StatusCode::OK,
        serde_json::to_vec(&body).unwrap_or_default(),
    ))
}
