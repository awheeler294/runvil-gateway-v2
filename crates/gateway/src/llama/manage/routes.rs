//! The route the llama.cpp side signs up: `GET /admin/llama/update`
//! (S-13.24), for this computer only (S-3.4), with the key or the sign-in
//! cookie (S-3.6).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use super::update_check::Check;
use crate::auth::query_value;
use crate::http::Gate;
use crate::http::error::{ApiError, json};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route, now};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static LLAMA_UPDATE: Route = Route {
    method: "GET",
    pattern: "/admin/llama/update",
    access: Access::ThisComputerKeyOrCookie,
    handler: update,
    doc: Operation {
        id: "get_llama_update",
        description: "Reports whether the Gateway's own llama.cpp install is out of date: the installed release and build, the latest official release, whether it is newer, how old the install is and the download size of an update, with the llama.cpp job (an install, update or switch) and its progress. \
            It installs nothing. \
            Only the Gateway's own install can be updated; for a llama-server named in the settings, by RUNVIL_LLAMA_SERVER or found on PATH, `supported` is false and `reason` says why. \
            The latest release is asked of GitHub at most once a day unless `force_refresh` is true.",
        tag: Tag::Llama,
        marks: Marks::READ,
        query: &[Parameter {
            name: "force_refresh",
            description: "`true` to ask GitHub again instead of using the answer kept for a day (not while GitHub is rate limiting).",
            required: false,
            schema: schema::<bool>,
            example: "true",
        }],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The install, the latest release and the job.",
            content: Content::Json {
                schema: schema::<Check>,
                example: include_str!("examples/get_llama_update.json"),
            },
        }],
    },
};

/// `force_refresh` from `query`: `true` or `false`, `false` when left out.
fn force_refresh(query: &str) -> Result<bool, ApiError> {
    match query_value(query, "force_refresh").as_deref() {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(ApiError::malformed("`force_refresh` must be true or false")),
    }
}

/// `GET /admin/llama/update` (S-13.24).
fn update(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let force = match force_refresh(parts.uri.query().unwrap_or_default()) {
        Ok(force) => force,
        Err(error) => return now(error.into_response()),
    };
    Box::pin(async move {
        let update = gate.llama.update_check(force).await;
        json(
            StatusCode::OK,
            serde_json::to_vec(&update).unwrap_or_default(),
        )
    })
}
