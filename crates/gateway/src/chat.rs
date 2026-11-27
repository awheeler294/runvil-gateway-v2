//! `POST /v1/chat/completions` for the local models (C-4.1 to C-4.5,
//! S-4.2, S-4.3).
//!
//! The body must be a JSON object (S-4.2); its key order is kept (S-5.16).
//! The model is chosen by its exact name or a model file's public name
//! (S-9.9), or, with no `model`, as S-4.1 says. A known model that is not
//! ready is answered at once, before any stream starts (S-10.3): 503 `model_provisioning` while it downloads
//! (S-18.34) and, for a start-up model, while llama.cpp is installed
//! automatically (S-13.41), `model_loading` while it starts, `model_not_loaded`
//! otherwise, each with `Retry-After: 5` (C-11.3). A ready model's server
//! gets the body S-5.13 builds, with thinking switched for its chat
//! template (S-6.13, S-6.15), and its reply is passed on
//! ([`upstream`], [`stream`]) within the first-word and stall limits
//! ([`limits`], S-8.5, S-8.6).
//!
//! A model whose model server died is loaded again first, and the request
//! then goes to the new model server (S-1.17). A request that could not
//! connect at all is sent once more, after that same check (S-1.13).
//!
//! Not built yet (LATER.md): the request checks of section 5, waiting for
//! a request slot and its time limit (S-8.12, S-8.14), the early stream's
//! `: queued`, `: admitted` and request id (S-8.2), prompt progress
//! (S-8.3), and aliases and other names (S-9.10). A chat naming an online
//! model goes to its provider instead ([`online`]).

mod body;
mod limits;
pub(crate) mod online;
mod routes;
mod sse;
mod stream;
mod thinking;
mod upstream;
pub(crate) mod web_search;

use std::fmt::Write as _;
use std::time::Duration;

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::StreamExt as _;
use serde_json::{Map, Value};

use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType};
use crate::http::registry::Credential;
use crate::library::hide::{hide_paths, is_location, public_name};
use crate::llama::install::percent;
use crate::llama::models::{InProgress, Models, State, Upstream};

pub(crate) use limits::Limits;

/// How long connecting to a model server may take.
const CONNECT_LIMIT: Duration = Duration::from_secs(5);

/// How long an unused connection to a model server is kept (S-1.13).
const IDLE_LIMIT: Duration = Duration::from_secs(2);

/// What the chat route needs; one per Gateway.
#[derive(Debug)]
pub(crate) struct Relay {
    /// The client for model servers: no proxy, no redirects.
    client: reqwest::Client,
    /// The keep-alive interval and the reply limits (S-8.1, S-8.5, S-8.6),
    /// replaced at apply and read at each request (S-2.9).
    limits: std::sync::RwLock<Limits>,
    /// The connections and online models, and the client for providers
    /// (section 16).
    pub(crate) providers: online::Providers,
    /// The web search in effect and the client for its provider
    /// (`POST /v1/tools/web_search`, S-23.9).
    pub(crate) search: web_search::Search,
}

impl Relay {
    /// A relay keeping to `limits`.
    pub(crate) fn new(limits: Limits) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_LIMIT)
            .pool_idle_timeout(IDLE_LIMIT)
            .build()
            .map_err(|error| format!("cannot make an HTTP client ({error})"))?;
        Ok(Self {
            client,
            limits: std::sync::RwLock::new(limits),
            providers: online::Providers::new()?,
            search: web_search::Search::new()?,
        })
    }

    /// The limits in effect, for a request starting now.
    pub(crate) fn limits(&self) -> Limits {
        *self
            .limits
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Takes `limits` from the next request on (an apply, S-2.9).
    pub(crate) fn set_limits(&self, limits: Limits) {
        *self
            .limits
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = limits;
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
    let keyless = request.extensions().get::<Credential>() == Some(&Credential::Nothing);
    let bytes = read_body(request).await?;
    let request: Value = serde_json::from_slice(&bytes)
        .map_err(|error| ApiError::malformed(format!("request body is not valid JSON: {error}")))?;
    let Value::Object(mut request) = request else {
        return Err(ApiError::malformed("request body must be a JSON object"));
    };
    // `n` comes right after the body, before the model (S-5.2).
    online::count(&mut request)?;
    if let Some(Value::String(name)) = request.get("model")
        && gate.chat.providers.has(name)
    {
        let name = name.clone();
        let started = tokio::time::Instant::now();
        return online::answer(&gate.chat, &name, request, keyless, started).await;
    }
    let name = choose(&gate.models, &gate.library.order(), &request)?;
    // In progress from the moment its model is chosen (S-10.10).
    let in_progress = gate.models.request(&name);
    // The first-word clock starts here (S-8.5).
    let started = tokio::time::Instant::now();
    let sent = send(gate, &name, &request, started).await;
    let response = match sent {
        // The request certainly never left: sent once more, to a model
        // server started again if this one died (S-1.13, S-1.17).
        Err(error) if error.code() == CONNECT_FAILED => send(gate, &name, &request, started).await,
        sent => sent,
    }
    .map_err(|error| named_as(error, &name))?;
    Ok(held(response, in_progress))
}

/// `error` about the model `name` as a caller sees it (S-3.9, S-3.10): a
/// model named by its file's location is named by its public name (S-9.9),
/// and no path is shown; other errors are kept as they are.
fn named_as(error: ApiError, name: &str) -> ApiError {
    if !is_location(name) {
        return error;
    }
    let shown = public_name(name);
    error.map_message(|message| hide_paths(&message.replace(name, &shown)))
}

/// The code of a request that could not connect to its model server.
const CONNECT_FAILED: &str = "upstream_connect";

/// Sends `request` to the model server of `name`, started again first if
/// it died (S-1.17), its first-word clock started at `started` (S-8.5).
async fn send(
    gate: &Gate,
    name: &str,
    request: &Map<String, Value>,
    started: tokio::time::Instant,
) -> Result<Response, ApiError> {
    start_again_if_dead(gate, name).await?;
    // A start-up model waiting while llama.cpp is installed automatically
    // (S-13.41).
    if gate.loads.installing()
        && gate
            .models
            .find(name)
            .is_some_and(|found| found.state == State::Unloaded && found.waiting)
    {
        return Err(crate::llama::loads::provisioning::installing());
    }
    let (upstream, own_parallel) = ready(&gate.models, name)?;
    let body = body::build(request, (name, own_parallel), upstream.template.as_ref());
    // Its errors, mid-stream ones included, name it by its public name.
    upstream::send(&gate.chat, &public_name(name), &upstream, &body, started).await
}

/// Before a model is used: a model server found exited is noticed, and a
/// model whose model server died is loaded again from scratch, by the same
/// rules as any load (S-1.17); a failed restart is a failed load (S-10).
async fn start_again_if_dead(gate: &Gate, name: &str) -> Result<(), ApiError> {
    crate::llama::load::notice_if_exited(&gate.models, name);
    if gate.models.has_died(name) {
        gate.loads.restart(name).await?;
    }
    Ok(())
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

/// The request's JSON body ([`read_json`]).
async fn read_body(request: Request) -> Result<Vec<u8>, ApiError> {
    let (parts, body) = request.into_parts();
    read_json(&parts, body).await
}

/// The model the request names (S-4.1): its exact name, letter case
/// counting, else the public name of a model named by its location, as the
/// model list shows it (S-9.9, [`Models::reached`] with the library's order
/// `order`); with no `model`, the only model the Gateway knows, else the
/// only one running. The model's own name is what goes on (S-9.10).
fn choose(
    models: &Models,
    order: &[String],
    request: &Map<String, Value>,
) -> Result<String, ApiError> {
    match request.get("model") {
        Some(Value::String(name)) => match models.reached(name, order) {
            Some(reached) => {
                if reached != *name {
                    tracing::info!("model \"{name}\" matched model \"{reached}\"");
                }
                Ok(reached)
            }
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

/// How to reach `name`'s model server, with its entry's own
/// `parallel_tool_calls` (S-5.13), or the 503 for a model that is not
/// ready (S-10.3, S-18.34, C-11.3).
fn ready(models: &Models, name: &str) -> Result<(Upstream, Option<bool>), ApiError> {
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
        State::Ready => found
            .upstream
            .map(|upstream| (upstream, found.parallel_tool_calls))
            .ok_or_else(not_loaded),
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
