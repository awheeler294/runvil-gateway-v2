//! `POST /v1/rerank` (S-15.43, C-15.2): Jina's and Cohere's rerank shape
//! for key and sign-in cookie holders (the route's access, S-3.2, S-3.6).
//!
//! The body is checked first ([`input`]), before any model is chosen. The
//! model is named as on `POST /v1/embeddings` (S-9.11) and must be of kind
//! `classifier` (C-11.3): a local model whose entry says so, started in
//! rerank mode (S-15.44), or an online model of that kind, whose request
//! goes to its provider (S-16.5). The request goes on as it came; the
//! answer's results are checked and its `model` is the name the request
//! used ([`checked`]), other fields passing through.
//!
//! Not built yet (feature 21's later milestones): the wait for a request
//! slot (S-8.12).

mod input;
mod routes;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::Value;

use super::choose::Chosen;
use super::embeddings::{kind_mismatch, kind_of, rebuilt, whole};
use super::online::{self, Route};
use super::stream::Shape;
use super::{Ask, chosen, held, read_body, relayed};
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::library::hide::public_name;
use crate::library::names::Forms;
use crate::llama::models::ModelKind;

/// The route's path.
const PATH: &str = "/v1/rerank";

/// Answers `POST /v1/rerank`.
async fn handle(gate: &Gate, request: Request) -> Response {
    let answered = match read_body(request).await {
        Ok(bytes) => answer(gate, &bytes).await,
        Err(error) => Err(error),
    };
    answered.unwrap_or_else(ApiError::into_response)
}

/// The answer to the body `bytes`, or the failure before any reply started.
async fn answer(gate: &Gate, bytes: &[u8]) -> Result<Response, ApiError> {
    let request = input::parse(bytes)?;
    // Checked to be text.
    let asked = request
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let name = match chosen(gate, &request, true, Forms::Aliases)? {
        Chosen::Online(name) => {
            let started = tokio::time::Instant::now();
            let route = Route::Passed(PATH, Shape::Chat);
            let reply = online::answer(&gate.chat, &name, request, false, started, route).await?;
            return match reply.status() {
                StatusCode::OK => checked(reply, &asked).await,
                _ => Ok(reply),
            };
        }
        Chosen::Local(name) => name,
    };
    let kind = kind_of(gate, &name).unwrap_or_default();
    if kind != ModelKind::Classifier {
        return Err(kind_mismatch(
            &public_name(&name),
            kind,
            ModelKind::Classifier,
        ));
    }
    // In progress from the moment its model is chosen (S-10.10).
    let in_progress = gate.models.request(&name);
    let reply = relayed(gate, &name, Ask::Post(PATH, &request, None)).await?;
    if reply.status() != StatusCode::OK {
        return Ok(held(reply, in_progress));
    }
    let checked = checked(reply, &asked).await;
    drop(in_progress);
    checked
}

/// `reply` (a 200) as it is when every result is an object with an `index`
/// and a `relevance_score`, its `model` set to `asked`; else the 502
/// (S-15.43). A body that breaks or stalls is cut off ([`whole`]).
async fn checked(reply: Response, asked: &str) -> Result<Response, ApiError> {
    let (parts, bytes) = match whole(reply).await {
        Ok(read) => read,
        Err(cut) => return Ok(*cut),
    };
    let scored = |result: &Value| {
        let given = |field: &str| result.get(field).is_some_and(|value| !value.is_null());
        given("index") && given("relevance_score")
    };
    let mut answer: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let fine = answer
        .get("results")
        .and_then(Value::as_array)
        .is_some_and(|results| results.iter().all(scored));
    let Some(fields) = answer.as_object_mut().filter(|_| fine) else {
        return Err(ApiError::new(
            StatusCode::BAD_GATEWAY,
            ErrorType::Server,
            "upstream_protocol",
            format!(
                "The reply for model {asked} is not a rerank answer: it needs a list `results` of objects with `index` and `relevance_score`."
            ),
        ));
    };
    fields.insert("model".to_owned(), Value::String(asked.to_owned()));
    Ok(rebuilt(parts, answer.to_string().into()))
}
