//! `POST /v1/chat/completions` for the local models (C-4.1 to C-4.5,
//! S-4.2, S-4.3).
//!
//! The body must be a JSON object (S-4.2); its key order is kept (S-5.16).
//! The model is chosen by its exact name, or, with no `model`, as S-4.1
//! says. A known model that is not ready is answered at once, before any
//! stream starts (S-10.3): 503 `model_provisioning` while it downloads
//! (S-18.34), `model_loading` while it starts, `model_not_loaded`
//! otherwise, each with `Retry-After: 5` (C-11.3). A ready model's server
//! gets the body S-5.13 builds, with thinking switched for its chat
//! template (S-6.13, S-6.15), and its reply is passed on
//! ([`upstream`], [`stream`]).
//!
//! Not built yet (LATER.md): the request checks of section 5, waiting for
//! a request slot and the time limits of section 8, the early stream's
//! `: queued`, `: admitted` and request id (S-8.2), prompt progress
//! (S-8.3), starting a dead model server again
//! (S-1.17), aliases and other names (S-9.10), online models, and the
//! `[server] max_request_mb` setting (S-2.29: its default, 64 MiB, is
//! used).

mod body;
mod routes;
mod stream;
mod thinking;
mod upstream;

use std::fmt::Write as _;
use std::time::Duration;

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::StreamExt as _;
use serde_json::{Map, Value};

use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::llama::install::percent;
use crate::llama::models::{InProgress, Models, State, Upstream};

/// How long connecting to a model server may take.
const CONNECT_LIMIT: Duration = Duration::from_secs(5);

/// How long an unused connection to a model server is kept (S-1.13).
const IDLE_LIMIT: Duration = Duration::from_secs(2);

/// The largest request body, in bytes: S-2.29's default of 64 MiB.
const BODY_LIMIT: usize = 64 * 1024 * 1024;

/// What the chat route needs; one per Gateway.
#[derive(Debug)]
pub(crate) struct Relay {
    /// The client for model servers: no proxy, no redirects.
    client: reqwest::Client,
    /// `[timeouts] keepalive_seconds` (S-8.1).
    keepalive: Duration,
}

impl Relay {
    /// A relay sending keep-alive comments after `keepalive` of silence.
    pub(crate) fn new(keepalive: Duration) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_LIMIT)
            .pool_idle_timeout(IDLE_LIMIT)
            .build()
            .map_err(|error| format!("cannot make an HTTP client ({error})"))?;
        Ok(Self { client, keepalive })
    }
}

/// Answers `POST /v1/chat/completions`.
async fn completions(gate: &Gate, request: Request) -> Response {
    match answer(gate, request).await {
        Ok(response) => response,
        Err(error) => error.into_response(),
    }
}

/// The answer, or the failure before any reply started.
async fn answer(gate: &Gate, request: Request) -> Result<Response, ApiError> {
    let bytes = read_body(request).await?;
    let request: Value = serde_json::from_slice(&bytes)
        .map_err(|error| ApiError::malformed(format!("request body is not valid JSON: {error}")))?;
    let Value::Object(request) = request else {
        return Err(ApiError::malformed("request body must be a JSON object"));
    };
    let name = choose(&gate.models, &request)?;
    // In progress from the moment its model is chosen (S-10.10).
    let in_progress = gate.models.request(&name);
    let upstream = ready(&gate.models, &name)?;
    let body = body::build(&request, &name, upstream.template.as_ref());
    let response = upstream::send(&gate.chat, &name, &upstream, &body).await?;
    Ok(held(response, in_progress))
}

/// `response`, still counted in progress until its body's last byte has
/// been sent or dropped (S-10.10).
fn held(response: Response, in_progress: InProgress) -> Response {
    let (parts, body) = response.into_parts();
    let body = body.into_data_stream().map(move |chunk| {
        let _counted = &in_progress;
        chunk
    });
    Response::from_parts(parts, Body::from_stream(body))
}

/// The request's body, up to [`BODY_LIMIT`] bytes.
async fn read_body(request: Request) -> Result<Vec<u8>, ApiError> {
    let mut stream = request.into_body().into_data_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| {
            ApiError::malformed(format!("the request body could not be read: {error}"))
        })?;
        if bytes.len() + chunk.len() > BODY_LIMIT {
            return Err(ApiError::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                ErrorType::InvalidRequest,
                "request_too_large",
                format!(
                    "request body is larger than {} MB (server.max_request_mb)",
                    BODY_LIMIT / (1024 * 1024)
                ),
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// The model the request names (S-4.1): its exact name, letter case
/// counting; with no `model`, the only model the Gateway knows, else the
/// only one running.
fn choose(models: &Models, request: &Map<String, Value>) -> Result<String, ApiError> {
    match request.get("model") {
        Some(Value::String(name)) => match models.find(name) {
            Some(_) => Ok(name.clone()),
            None => Err(ApiError::new(
                StatusCode::NOT_FOUND,
                ErrorType::InvalidRequest,
                "model_not_found",
                format!("The model `{name}` does not exist."),
            )),
        },
        None | Some(Value::Null) => {
            let mut known = models.names();
            if known.len() == 1 {
                return Ok(known.remove(0));
            }
            let mut running = models.running();
            match running.len() {
                1 => Ok(running.remove(0)),
                0 => Err(ApiError::malformed(
                    "No model loaded. Load one with POST /admin/load-model first, or name one in `model`.",
                )),
                _ => Err(ApiError::malformed(
                    "`model` is required when more than one model is loaded",
                )),
            }
        }
        Some(_) => Err(ApiError::malformed("`model` must be a string")),
    }
}

/// How to reach `name`'s model server, or the 503 for a model that is not
/// ready (S-10.3, S-18.34, C-11.3).
fn ready(models: &Models, name: &str) -> Result<Upstream, ApiError> {
    let unavailable = |code: &'static str, message: String| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorType::Server,
            code,
            message,
        )
        .retry_after()
    };
    let not_loaded = || {
        unavailable(
            "model_not_loaded",
            format!(
                "The model `{name}` is not loaded, and loading the model a request names is turned off ([local] load_on_request). Load it first with POST /admin/load-model, or turn load_on_request on."
            ),
        )
    };
    let Some(found) = models.find(name) else {
        return Err(not_loaded());
    };
    match found.state {
        State::Ready => found.upstream.ok_or_else(not_loaded),
        State::Loading => Err(unavailable(
            "model_loading",
            format!("model is loading: {name}"),
        )),
        State::Downloading => {
            let mut message = format!("model is downloading: {name}");
            if let Some((done, total)) = found.download.filter(|(_, total)| *total > 0) {
                let _ = write!(message, " ({}% done)", percent(done, total));
            }
            Err(unavailable("model_provisioning", message))
        }
        // A start-up model waiting for its turn is still starting (S-1.2, C-11.3).
        State::Unloaded if found.waiting => Err(unavailable(
            "model_loading",
            format!("model is loading: {name}"),
        )),
        State::Unloaded | State::Failed => Err(not_loaded()),
    }
}

#[cfg(test)]
#[path = "chat-tests.rs"]
mod tests;
