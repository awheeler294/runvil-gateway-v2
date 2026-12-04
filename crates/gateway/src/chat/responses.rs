//! `POST /v1/responses`, OpenAI's Responses format (S-4.9).
//!
//! The model is chosen as a chat's is (S-4.1). An online model's request
//! goes to its provider ([`super::online`], S-16.4 to S-16.6). For a local
//! model, S-5.5's checks come first ([`checks`]), before anything is
//! loaded; the body is then passed to the model server's own
//! `/v1/responses` as S-4.2 says, and its reply comes back plain or
//! streamed. A stream ends well at `response.completed`,
//! `response.incomplete` or `response.failed`, as at `data: [DONE]` (the
//! conductor's ruling); an early stream's error is `response.failed`
//! (S-8.2). The Gateway's own errors in a stream that has started are
//! S-8.7's `data: {"error": ...}` (KNOWN-ISSUES.md K-33; PLAN-14.md
//! question B).

mod checks;
mod routes;

use axum::response::Response;
use serde_json::{Map, Value};

use super::choose::Chosen;
use super::online::{self, Route};
use super::stream::Shape;
use super::{Ask, chosen, held, relayed};
use crate::http::Gate;
use crate::http::error::ApiError;
use crate::library::names::Forms;
use crate::log::monitor::Recording;

/// The route's path.
pub(super) const PATH: &str = "/v1/responses";

/// The answer to a Responses `request`, as [`super::completions::answer`]
/// answers its own.
pub(super) async fn answer(
    gate: &Gate,
    (keyless, forgiving): (bool, bool),
    request: Map<String, Value>,
    recording: Option<&Recording>,
) -> Result<Response, ApiError> {
    let name = match chosen(gate, &request, forgiving, Forms::Aliases)? {
        Chosen::Local(name) => name,
        Chosen::Online(name) => {
            let started = tokio::time::Instant::now();
            // Passed on as it comes (S-16.7).
            let route = Route::Passed(PATH, Shape::Responses);
            return online::answer(&gate.chat, &name, request, keyless, started, route).await;
        }
    };
    if let Some(recording) = recording {
        recording.chose_local(&name);
    }
    super::checks::kind(gate, &name)?;
    checks::check(&request)?;
    let in_progress = gate.models.request(&name);
    let response = relayed(
        gate,
        &name,
        Ask::Post(PATH, &request, Some(Shape::Responses)),
    )
    .await?;
    Ok(held(response, in_progress))
}
