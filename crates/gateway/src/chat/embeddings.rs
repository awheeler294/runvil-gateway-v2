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
//! Not built yet (feature 21's later milestones): the default embedding
//! model and its helper, and a known non-embedding model answered by it
//! (S-15.32, S-15.36, S-15.37), the shortening of inputs too long
//! (S-15.34), and the wait for a request slot (S-8.12).

mod input;
mod routes;

use std::io;

use axum::body::{Body, Bytes, to_bytes};
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::response::Response;
use serde_json::{Map, Value};

use super::choose::Chosen;
use super::online::{self, Route};
use super::stream::Shape;
use super::{Ask, chosen, held, read_object, relayed};
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::library::hide::public_name;
use crate::library::names::Forms;
use crate::llama::models::ModelKind;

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
    // A `model` left out is one that is empty (S-15.32).
    if matches!(request.get("model"), Some(Value::Null))
        || matches!(request.get("model"), Some(Value::String(name)) if name.is_empty())
    {
        request.shift_remove("model");
    }
    let named = if request.contains_key("model") {
        chosen(gate, &request, true, Forms::Aliases)?
    } else {
        match first_embedding(gate) {
            Some(name) => Chosen::Local(name),
            None => chosen(gate, &request, true, Forms::Aliases)?,
        }
    };
    let name = match named {
        Chosen::Local(name) => name,
        Chosen::Online(name) => {
            let started = tokio::time::Instant::now();
            let route = Route::Passed(PATH, Shape::Chat);
            return online::answer(&gate.chat, &name, request, false, started, route).await;
        }
    };
    if let Some(kind) = kind_of(gate, &name)
        && kind != ModelKind::Embedding
    {
        return Err(kind_mismatch(&public_name(&name), kind));
    }
    let dimensions = request.shift_remove("dimensions");
    request.shift_remove("truncate");
    // In progress from the moment its model is chosen (S-10.10).
    let in_progress = gate.models.request(&name);
    let response = relayed(gate, &name, Ask::Post(PATH, &request, None)).await?;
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

/// The first loaded, `ready` local model that makes embeddings (S-15.32).
fn first_embedding(gate: &Gate) -> Option<String> {
    gate.models
        .running()
        .into_iter()
        .find(|name| kind_of(gate, name) == Some(ModelKind::Embedding))
}

/// The kind of the local model `name` when it is known now: as listed
/// while it is ready (its file read at the load, S-9.16), else as its
/// entry's `kind` says; `None` when neither tells (nothing is read from
/// disk, decision 505).
fn kind_of(gate: &Gate, name: &str) -> Option<ModelKind> {
    gate.models.listed_kind(name).or_else(|| {
        gate.library
            .local_models()
            .iter()
            .find(|entry| entry.name == name)
            .and_then(|entry| entry.kind.as_deref())
            .map(|kind| ModelKind::of(Some(kind)))
    })
}

/// The refusal of a local model of the wrong kind (C-11.3, S-16.5's words).
fn kind_mismatch(shown: &str, kind: ModelKind) -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        ErrorType::InvalidRequest,
        "kind_mismatch",
        format!(
            "The model `{shown}` is a {} model; this route needs a embedding model.",
            kind.name()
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
    let (mut parts, body) = response.into_parts();
    // The body comes within the stall limit like any plain reply's (S-8.6);
    // one that breaks or stalls is cut off with nothing added, as the
    // other routes cut one off.
    let Ok(bytes) = to_bytes(body, ANSWER_LIMIT).await else {
        let cut =
            futures_util::stream::once(async { Err::<Bytes, _>(io::Error::other("cut off")) });
        return Ok(Response::from_parts(parts, Body::from_stream(cut)));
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
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.remove(header::TRANSFER_ENCODING);
    Ok(Response::from_parts(parts, Body::from(bytes)))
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
