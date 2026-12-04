//! `POST /v1/chat/completions` for the local models (C-4.1 to C-4.5,
//! S-4.2, S-4.3), and the other model-round routes that share its relay:
//! old-style completions ([`mod@completions`], S-4.4), Responses
//! ([`responses`], S-4.9) and Anthropic Messages ([`messages`], S-4.6 to
//! S-4.8).
//!
//! The body must be a JSON object (S-4.2); its key order is kept (S-5.16).
//! The model is chosen by its exact name, an alias, a model file's public
//! name or, with the key or the cookie, a forgiving name ([`choose`], S-9.10,
//! S-9.13), or, with no `model`, as S-4.1 says; a model the
//! library found on disk and never loaded is `model_not_loaded`. A known model that is not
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
//! then goes to the new model server (S-1.17); with `[local]
//! load_on_request` a model that is not ready is loaded for the request
//! the same way ([`mod@on_request`], S-10.2). A request that could not
//! connect at all is sent once more, after that same check (S-1.13).
//!
//! A chat to a local model is checked first ([`checks`], S-5.1: the model's
//! kind, S-5.3, S-5.8 to S-5.12). Not built yet (LATER.md): the clean-up of
//! section 5 (S-5.13 on), waiting for
//! a request slot and its time limit (S-8.12, S-8.14), the early stream's
//! `: queued`, `: admitted` and request id (S-8.2), prompt progress
//! (S-8.3). A chat naming an online model, or an alias of one, goes to its
//! provider instead ([`online`]).

mod body;
mod checks;
mod choose;
mod completions;
mod count;
mod embeddings;
mod limits;
mod llama_routes;
mod messages;
mod on_request;
pub(crate) mod online;
mod read;
mod rerank;
mod responses;
mod routes;
mod several;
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
use crate::library::names::Forms;
use crate::llama::install::percent;
use crate::llama::models::{InProgress, Models, State, Upstream};
use choose::Chosen;
use on_request::{Held, Sent};
use stream::Shape;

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

/// Answers `POST /v1/chat/completions` ([`monitored`]).
async fn completions(gate: &Gate, request: Request) -> Response {
    monitored(gate, request, Round::Chat).await
}

/// A model-round route the request monitor records (S-21.14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Round {
    /// `POST /v1/chat/completions`.
    Chat,
    /// `POST /v1/completions`.
    Completions,
    /// `POST /v1/responses`.
    Responses,
    /// `POST /v1/messages`, its errors in Anthropic's shape (S-4.8).
    Messages,
}

/// Answers a request on the model-round route `round`. A body that is a
/// JSON object is recorded in the request monitor while it is on, refused
/// or not, and its reply carries the row's id (S-21.14, S-21.24);
/// recording never changes the answer.
async fn monitored(gate: &Gate, request: Request, round: Round) -> Response {
    let arrived = std::time::Instant::now();
    let credential = request.extensions().get::<Credential>().copied();
    let route = request.uri().path().to_owned();
    let refusal = |error: ApiError| match round {
        Round::Messages => messages::response(error),
        _ => error.into_response(),
    };
    let body = match read_object(request).await {
        Ok(body) => body,
        Err(error) => return refusal(error),
    };
    let with_key = matches!(
        credential,
        Some(Credential::Key | Credential::NamedKey(..) | Credential::Cookie)
    );
    let recording = gate.monitor.start(&route, &body, with_key, arrived);
    let keyless = credential == Some(Credential::Nothing);
    let answered = match round {
        Round::Chat => answer(gate, credential, body, recording.as_ref()).await,
        Round::Completions => {
            completions::answer(gate, (keyless, with_key), body, recording.as_ref()).await
        }
        Round::Responses => {
            responses::answer(gate, (keyless, with_key), body, recording.as_ref()).await
        }
        Round::Messages => {
            messages::answer(gate, (keyless, with_key), body, recording.as_ref()).await
        }
    };
    let response = answered.unwrap_or_else(refusal);
    match recording {
        Some(recording) => recording.reply(response),
        None => response,
    }
}

/// The request's body, which must be a JSON object (S-4.2).
async fn read_object(request: Request) -> Result<Map<String, Value>, ApiError> {
    object_of(&read_body(request).await?)
}

/// `bytes` as the JSON object a body must be (S-4.2).
fn object_of(bytes: &[u8]) -> Result<Map<String, Value>, ApiError> {
    let request: Value = serde_json::from_slice(bytes)
        .map_err(|error| ApiError::malformed(format!("request body is not valid JSON: {error}")))?;
    match request {
        Value::Object(request) => Ok(request),
        _ => Err(ApiError::malformed("request body must be a JSON object")),
    }
}

/// The answer to `request`, let in by `credential`, or the failure before
/// any reply started; `recording` learns the local model chosen.
async fn answer(
    gate: &Gate,
    credential: Option<Credential>,
    mut request: Map<String, Value>,
    recording: Option<&crate::log::monitor::Recording>,
) -> Result<Response, ApiError> {
    let keyless = credential == Some(Credential::Nothing);
    // Forgiving names only with the key or the cookie (S-9.11, S-3.2).
    let forgiving = matches!(
        credential,
        Some(Credential::Key | Credential::NamedKey(..) | Credential::Cookie)
    );
    // `n` comes right after the body, before the model (S-5.2).
    online::count(&mut request)?;
    let name = match chosen(gate, &request, forgiving, Forms::Aliases)? {
        Chosen::Local(name) => name,
        Chosen::Online(name) => {
            let started = tokio::time::Instant::now();
            return online::answer(
                &gate.chat,
                &name,
                request,
                keyless,
                started,
                online::Route::Chat,
            )
            .await;
        }
    };
    if let Some(recording) = recording {
        recording.chose_local(&name);
    }
    // S-5.1 steps 4 and 5, before anything is loaded or switched, and the
    // model's kind (C-11.3).
    checks::kind(gate, &name)?;
    checks::before_switch(&request)?;
    checks::before_load(&request)?;
    checks::tools_refused(gate, &name, &request).await?;
    // In progress from the moment its model is chosen (S-10.10).
    let in_progress = gate.models.request(&name);
    // Several answers are asked one after another (S-5.27); the model
    // counts one request in progress throughout (S-5.30).
    let response = if several::wanted(&request) > 1 {
        several::answer(gate, &name, &request).await?
    } else {
        relayed(gate, &name, Ask::Chat(&request)).await?
    };
    Ok(held(response, in_progress))
}

/// What a request asks of its model's server.
#[derive(Debug, Clone, Copy)]
enum Ask<'a> {
    /// A chat, its body built as S-5.13 says.
    Chat(&'a Map<String, Value>),
    /// An old-style completion, its body as S-4.4 says.
    Completions(&'a Map<String, Value>),
    /// `POST` to the path with the body as S-4.2 says
    /// ([`llama_routes::passed`]); a route that streams gives its shape.
    Post(&'static str, &'a Map<String, Value>, Option<Shape>),
    /// `GET` the path, without the caller's query.
    Get(&'static str),
}

impl Ask<'_> {
    /// The shape of its route, when it has one: the error events and reply
    /// changes of a route that streams.
    fn shape(self) -> Option<Shape> {
        match self {
            Self::Chat(_) => Some(Shape::Chat),
            Self::Completions(request) => Some(Shape::Completions {
                usage: completions::wants_usage(request),
            }),
            Self::Post(_, _, shape) => shape,
            Self::Get(_) => None,
        }
    }
}

/// The answer of `name`'s model server to `ask`, its errors naming the
/// model as a caller sees it. A request that certainly never left is sent
/// once more, to a model server started again if this one died (S-1.13,
/// S-1.17).
async fn relayed(gate: &Gate, name: &str, ask: Ask<'_>) -> Result<Response, ApiError> {
    // The first-word clock starts here (S-8.5).
    let started = tokio::time::Instant::now();
    let sent = send(gate, name, ask, started).await;
    match sent {
        Err(error) if error.code() == CONNECT_FAILED => send(gate, name, ask, started).await,
        sent => sent,
    }
    .map_err(|error| named_as(error, name))
}

/// The model `request` names (S-4.1, [`choose::choose`]), matched against
/// the local models the library and the states know, the online models, the
/// aliases in effect and, with `forgiving` (the key or the cookie), the
/// library's keys for forgiving names (S-9.11), all read from memory
/// (decision 505).
fn chosen(
    gate: &Gate,
    request: &Map<String, Value>,
    forgiving: bool,
    forms: Forms,
) -> Result<Chosen, ApiError> {
    with_known(gate, forgiving, |known| {
        choose::choose(&gate.models, known, request, forms)
    })
}

/// `then` given what a name is matched against (S-9.10): the local models
/// in the library's order, the online models, the aliases and, with
/// `forgiving`, the library's keys for forgiving names.
fn with_known<T>(gate: &Gate, forgiving: bool, then: impl FnOnce(choose::Known<'_>) -> T) -> T {
    let local = gate.models.known_in(&gate.library.order());
    let online: Vec<String> = gate
        .chat
        .providers
        .get()
        .models
        .iter()
        .map(|model| model.name.clone())
        .collect();
    let aliases = gate.library.aliases();
    let keyed = forgiving.then(|| gate.library.keyed());
    then((&local, &online, &aliases, keyed.as_deref()))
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

/// Sends `ask` to the model server of `name`, started again first if it
/// died (S-1.17), its first-word clock started at `started` (S-8.5).
async fn send(
    gate: &Gate,
    name: &str,
    ask: Ask<'_>,
    started: tokio::time::Instant,
) -> Result<Response, ApiError> {
    if on_request::needs(gate, name) {
        // A request that streams waits inside its early stream (S-8.2),
        // unless its load downloads (S-8.2's exception, S-18).
        if let Some(held) = Held::of(ask)
            && !gate.loads.would_download(name).await
        {
            return on_request::send_early(gate, name, held, started).await;
        }
        let clock = limits::Clock::start(gate.chat.limits(), started);
        on_request::wait(&gate.loads, &clock, name).await?;
    }
    on_request::installing(&gate.loads, &gate.models, name)?;
    let (upstream, own_parallel) = ready(&gate.models, name)?;
    // Its errors, mid-stream ones included, name it by its public name.
    let shown = public_name(name);
    let words = on_request::words_of(&gate.library, name, ask, &upstream).await;
    match on_request::sent(
        &gate.models,
        name,
        ask,
        (&upstream, own_parallel),
        words.as_deref(),
    ) {
        Sent::Post(path, body) => {
            let shape = ask.shape();
            upstream::send(&gate.chat, &shown, &upstream, (path, &body, shape), started).await
        }
        Sent::Get(path) => upstream::get(&gate.chat, &shown, &upstream, path, started).await,
    }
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

#[cfg(test)]
#[path = "chat/monitor-tests.rs"]
mod monitor_tests;

#[cfg(test)]
#[path = "chat/fake-server-tests.rs"]
mod fake_server;

#[cfg(test)]
#[path = "chat/serving-tests.rs"]
mod serving_tests;

#[cfg(test)]
#[path = "chat/count-tests.rs"]
mod count_tests;

#[cfg(test)]
#[path = "chat/embeddings-tests.rs"]
mod embeddings_tests;

#[cfg(test)]
#[path = "chat/rerank-tests.rs"]
mod rerank_tests;
