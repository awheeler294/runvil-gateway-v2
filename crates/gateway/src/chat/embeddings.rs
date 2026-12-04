//! `POST /v1/embeddings` (S-15.31, C-15.1): OpenAI's embeddings route for
//! key and sign-in cookie holders (the route's access, S-3.2, S-3.6).
//!
//! The request's input is checked first ([`input`]), before any model is
//! chosen. The model is chosen as S-15.32 says: a `model` named as on the
//! other routes (S-9.11); with none, the first loaded, `ready` local model
//! that makes embeddings, else the usual rules (S-4.1). An online model's
//! request goes to its provider as it is, for a model of kind `embedding`
//! (S-16.4, S-16.5). A local model must be an embedding model (C-11.3,
//! C-15.1); `truncate` and `dimensions` are taken out of the request that
//! goes on, and the answer's vectors must have the width `dimensions`
//! asks for (S-15.35). The model server's answer, its status and headers
//! go back as they came.
//!
//! A model named as the default embedding model, a local model known not
//! to make embeddings, or no model at all may be answered by the default
//! embedding model, which is the helper the Gateway adds on first need and
//! loads whatever `load_on_request` says (S-15.32, S-15.36, [`pick`],
//! [`helper`]). Inputs the model server refuses as too large are cut and
//! sent again ([`retry`], S-15.34).
//!
//! Not built yet (feature 21's later milestones): the wait for a request
//! slot (S-8.12).

mod helper;
mod input;
mod pick;
mod retry;
mod routes;

pub(super) use pick::kind_of;

use std::io;

use axum::body::{Body, Bytes, to_bytes};
use axum::extract::Request;
use axum::http::response::Parts;
use axum::http::{StatusCode, header};
use axum::response::Response;
use serde_json::{Map, Value};

use super::limits::Clock;
use super::online::{self, Route};
use super::stream::Shape;
use super::{held, read_object};
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::library::hide::public_name;
use crate::llama::models::ModelKind;
use pick::Picked;

/// The route's path.
const PATH: &str = "/v1/embeddings";

/// The most an embeddings answer may be when its width is checked.
const ANSWER_LIMIT: usize = 512 * 1024 * 1024;

/// Answers `POST /v1/embeddings`.
async fn handle(gate: &Gate, request: Request) -> Response {
    let answered = match read_object(request).await {
        Ok(body) => answer(gate, body).await,
        Err(error) => Err(error),
    };
    answered.unwrap_or_else(ApiError::into_response)
}

/// The answer to `request`, or the failure before any reply started.
async fn answer(gate: &Gate, mut request: Map<String, Value>) -> Result<Response, ApiError> {
    input::check(&request)?;
    // The helper's wait and load count against the first-word limit from
    // here (S-8.5).
    let clock = Clock::start(gate.chat.limits(), tokio::time::Instant::now());
    // A `model` left out is one that is empty (S-15.32).
    if matches!(request.get("model"), Some(Value::Null))
        || matches!(request.get("model"), Some(Value::String(name)) if name.is_empty())
    {
        request.shift_remove("model");
    }
    let name = match pick::pick(gate, &request)? {
        Picked::Online(name) => {
            let started = tokio::time::Instant::now();
            let route = Route::Passed(PATH, Shape::Chat);
            return online::answer(&gate.chat, &name, request, false, started, route).await;
        }
        Picked::Local(name) => name,
        Picked::Helper => helper::name(gate, &clock).await?,
    };
    if let Some(kind) = pick::kind_of(gate, &name)
        && kind != ModelKind::Embedding
    {
        return Err(kind_mismatch(
            &public_name(&name),
            kind,
            ModelKind::Embedding,
        ));
    }
    let dimensions = request.shift_remove("dimensions");
    // `truncate` is true unless it is `false` (S-15.34).
    let truncate = request.shift_remove("truncate") != Some(Value::Bool(false));
    // In progress from the moment its model is chosen (S-10.10).
    let in_progress = gate.models.request(&name);
    if gate.models.helper_layers(&name).is_some() || gate.models.is_replaced(&name) {
        helper::loaded(gate, &clock, &name).await?;
    }
    let response = retry::send(gate, &name, &mut request, truncate).await?;
    match dimensions.filter(|wanted| !wanted.is_null()) {
        Some(wanted) if response.status() == StatusCode::OK => {
            let shown = public_name(&name);
            let checked = width_checked(response, &wanted, &shown).await;
            drop(in_progress);
            checked
        }
        _ => Ok(held(response, in_progress)),
    }
}

/// The refusal of a local model of the wrong kind, the route needing a
/// model of kind `wanted` (C-11.3, S-16.5's words).
pub(super) fn kind_mismatch(shown: &str, kind: ModelKind, wanted: ModelKind) -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        ErrorType::InvalidRequest,
        "kind_mismatch",
        format!(
            "The model `{shown}` is a {} model; this route needs a {} model.",
            kind.name(),
            wanted.name()
        ),
    )
}

/// `response` (a 200, the only answer S-15.35 checks) as it is when its first vector has the width
/// `wanted` (S-15.35), with its length worked out again; else the 400.
async fn width_checked(
    response: Response,
    wanted: &Value,
    shown: &str,
) -> Result<Response, ApiError> {
    let (parts, bytes) = match whole(response).await {
        Ok(read) => read,
        Err(cut) => return Ok(*cut),
    };
    let width = serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|answer| first_width(&answer));
    if width.is_none() || width != wanted.as_u64() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            ErrorType::InvalidRequest,
            "unsupported_parameter",
            format!("'dimensions' is not supported by {shown}."),
        ));
    }
    Ok(rebuilt(parts, bytes))
}

/// The head and the whole body of `response`. The body comes within the
/// stall limit like any plain reply's (S-8.6); one that breaks or stalls
/// is cut off with nothing added, as the other routes cut one off: that
/// reply is the `Err`.
pub(super) async fn whole(response: Response) -> Result<(Parts, Bytes), Box<Response>> {
    let (parts, body) = response.into_parts();
    if let Ok(bytes) = to_bytes(body, ANSWER_LIMIT).await {
        return Ok((parts, bytes));
    }
    let cut = futures_util::stream::once(async { Err::<Bytes, _>(io::Error::other("cut off")) });
    Err(Box::new(Response::from_parts(
        parts,
        Body::from_stream(cut),
    )))
}

/// A reply of `parts` with `bytes` as its body, its length worked out again.
pub(super) fn rebuilt(mut parts: Parts, bytes: Bytes) -> Response {
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.remove(header::TRANSFER_ENCODING);
    Response::from_parts(parts, Body::from(bytes))
}

/// The width of `answer`'s first vector: a list's length, or a base64
/// text's bytes divided by four; `None` for no vector or a text with other
/// characters.
fn first_width(answer: &Value) -> Option<u64> {
    match answer.get("data")?.get(0)?.get("embedding")? {
        Value::Array(numbers) => u64::try_from(numbers.len()).ok(),
        Value::String(text) => {
            let text = text.trim_end_matches('=');
            let valid = text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/');
            let bytes = u64::try_from(text.len()).ok()? * 3 / 4;
            valid.then_some(bytes / 4)
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "embeddings/helper-tests.rs"]
mod helper_tests;

#[cfg(test)]
#[path = "embeddings/retry-tests.rs"]
mod retry_tests;
