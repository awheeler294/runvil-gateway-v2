//! `POST /v1/chat/completions` to an online model on an OpenAI-style
//! connection (S-16.4, S-16.6 to S-16.13, S-16.21).
//!
//! After S-16.9's checks ([`checks`]), the request goes to `<base_url>`
//! plus `/chat/completions` with `model` replaced by the model's
//! `upstream` and S-8.17's four fields removed, every other field as sent,
//! in the caller's order (S-16.8). It carries `Content-Type`, the
//! endpoint's `headers` and its key as `Authorization: Bearer`, and nothing
//! of the caller's (S-16.11); no key header when it has no usable key
//! (S-16.13). Redirects are followed by the Gateway, and once one leaves
//! the endpoint's place the key and headers are not sent again (S-16.12,
//! decision 432). The provider's reply is passed on as S-16.7 says, within
//! the keep-alive and time limits (S-8.1, S-8.2, S-8.5, S-8.6); its error
//! answer as S-16.21 says, with its `Retry-After` on a 429 or 503 (S-8.31).
//! No request slot or line is taken (S-16.10). Anthropic and Gemini
//! connections are 29a-2's and 29a-3's: their chats are refused for now.

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the relay uses the translation from 16.10")
)]
mod anthropic;
mod checks;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the relay uses the reader from 16.10")
)]
mod events;

pub(super) use checks::count;

use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use axum::http::header::{CONTENT_TYPE, RETRY_AFTER};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use axum::response::Response;
use reqwest::Url;
use serde_json::{Map, Value};
use tokio::time::Instant;

use super::Relay;
use super::limits::Clock;
use super::upstream::{self, Fetched};
use crate::download::hub::{MAX_REDIRECTS, redirect, same_place};
use crate::http::error::{ApiError, ErrorType};
use crate::settings::online::{Endpoint, Online, OnlineModel, Protocol, address, is_nearby};
use crate::startup::causes;

/// How long connecting to a provider may take (S-16.6).
const CONNECT_LIMIT: Duration = Duration::from_secs(10);

/// The most of a provider's error answer that is read, in bytes.
const ERROR_BODY_LIMIT: usize = 64 * 1024;

/// S-8.17's fields, removed before the request is sent (decision 431).
const OWN_FIELDS: [&str; 4] = [
    "cancel_token",
    "conversation_id",
    "client_thread_id",
    "client_run_id",
];

/// The connections and online models in effect, and the client that
/// reaches them.
#[derive(Debug)]
pub(crate) struct Providers {
    /// The client for providers: the system's proxy settings, no
    /// compression asked for, redirects followed by [`fetch`].
    client: reqwest::Client,
    /// The connections and online models, replaced as a whole.
    online: RwLock<Arc<Online>>,
}

impl Providers {
    /// No connections yet.
    pub(super) fn new() -> Result<Self, String> {
        let client = crate::llama::github::outside_client()
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .no_zstd()
            .connect_timeout(CONNECT_LIMIT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| format!("cannot make an HTTP client ({error})"))?;
        Ok(Self {
            client,
            online: RwLock::new(Arc::new(Online::default())),
        })
    }

    /// The connections and online models in effect.
    pub(crate) fn get(&self) -> Arc<Online> {
        Arc::clone(&self.online.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Uses `online` from the next request on.
    pub(crate) fn set(&self, online: Online) {
        *self.online.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(online);
    }

    /// Whether `name` is an online model in effect.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.get().models.iter().any(|model| model.name == name)
    }
}

/// The load routes' refusal of an online model (S-10.5, S-10.8, S-10.28):
/// `nothing` for the load and unload routes, else the local-only wording
/// (S-10.22, S-9.17).
pub(crate) fn not_local(name: &str, nothing: bool) -> ApiError {
    let rest = if nothing {
        "there is nothing to load or unload"
    } else {
        "this route is only for local models"
    };
    ApiError::new(
        StatusCode::BAD_REQUEST,
        ErrorType::InvalidRequest,
        "model_not_local",
        format!("`{name}` is an online model; {rest}"),
    )
}

/// Answers a chat naming the online model `name`, `keyless` when the caller
/// came in by loopback trust alone; its first-word clock started at
/// `started`.
pub(super) async fn answer(
    relay: &Relay,
    name: &str,
    request: Map<String, Value>,
    keyless: bool,
    started: Instant,
) -> Result<Response, ApiError> {
    let online = relay.providers.get();
    let Some((model, endpoint)) = online.find(name) else {
        return Err(checks::not_found(name));
    };
    checks::check(&request, model, keyless)?;
    if endpoint.protocol != Protocol::OpenAi {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            ErrorType::InvalidRequest,
            "route_unsupported",
            format!("`/v1/chat/completions` is not available for the online model `{name}`"),
        ));
    }
    let body = outgoing(request, model);
    let streamed = body.get("stream") == Some(&Value::Bool(true));
    let bytes = serde_json::to_vec(&body).unwrap_or_default();
    let clock = Clock::start(relay.limits(), started);
    let job = Job {
        client: relay.providers.client.clone(),
        endpoint: endpoint.clone(),
        name: name.to_owned(),
        bytes,
    };
    let fetching = upstream::within(fetch(job), clock.clone());
    upstream::relay_reply(
        fetching,
        streamed,
        clock,
        format!("the provider for model {name}"),
    )
    .await
}

/// The body sent: `model` replaced by `upstream`, S-8.17's fields removed,
/// the rest in order (S-16.6, S-16.8).
fn outgoing(mut request: Map<String, Value>, model: &OnlineModel) -> Map<String, Value> {
    for field in OWN_FIELDS {
        request.shift_remove(field);
    }
    if let Some(slot) = request.get_mut("model") {
        *slot = Value::String(model.upstream.clone());
    } else {
        request.insert("model".to_owned(), Value::String(model.upstream.clone()));
    }
    request
}

/// One request to a provider.
struct Job {
    client: reqwest::Client,
    endpoint: Endpoint,
    name: String,
    bytes: Vec<u8>,
}

/// Sends `job`, following redirects: the 2xx reply, or the error answer.
async fn fetch(job: Job) -> Result<Fetched, ApiError> {
    let Job {
        client,
        endpoint,
        name,
        bytes,
    } = job;
    let address = format!("{}/chat/completions", endpoint.base_url);
    let base = Url::parse(&endpoint.base_url).ok();
    let mut url = Url::parse(&address).map_err(|error| unreachable(&name, &error.to_string()))?;
    let (mut method, mut body, mut carry) = (Method::POST, Some(bytes), true);
    for _ in 0..=MAX_REDIRECTS {
        carry = carry && base.as_ref().is_some_and(|base| same_place(base, &url));
        let mut request = client.request(method.clone(), url.clone());
        if let Some(body) = &body {
            request = request
                .header(CONTENT_TYPE, "application/json")
                .body(body.clone());
        }
        if carry {
            for (header, value) in &endpoint.headers {
                if let (Ok(header), Ok(value)) = (
                    HeaderName::from_bytes(header.as_bytes()),
                    HeaderValue::from_str(value),
                ) {
                    request = request.header(header, value);
                }
            }
            if let Some(key) = &endpoint.api_key {
                request = request.bearer_auth(key);
            }
        }
        let reply = request
            .send()
            .await
            .map_err(|error| failed(&name, &error))?;
        if let Some(next) = redirect(&url, &reply) {
            if !allowed(base.as_ref(), &next) {
                return Err(unreachable(
                    &name,
                    "it redirected to an address that is not allowed",
                ));
            }
            if !matches!(reply.status().as_u16(), 307 | 308) {
                (method, body) = (Method::GET, None);
            }
            url = next;
            continue;
        }
        return checked(reply, &name).await;
    }
    Err(unreachable(
        &name,
        &format!("more than {MAX_REDIRECTS} redirects"),
    ))
}

/// Whether a provider may redirect to `next` (decision 439): an address
/// S-16.24 allows, and one on this computer or the home network only on
/// the server written by hand (`base`'s scheme, host and port). The cloud
/// sheet's redirects use it too (decision 442).
pub(crate) fn allowed(base: Option<&Url>, next: &Url) -> bool {
    if address(next.as_str()).is_err() {
        return false;
    }
    !is_nearby(next.as_str())
        || base.is_some_and(|base| {
            base.scheme() == next.scheme()
                && base.host_str() == next.host_str()
                && base.port_or_known_default() == next.port_or_known_default()
        })
}

/// `reply`, when 2xx; else the provider's error answer (S-16.21, S-8.31).
async fn checked(reply: reqwest::Response, name: &str) -> Result<Fetched, ApiError> {
    let status = reply.status();
    if !status.is_success() {
        let wait = reply
            .headers()
            .get(RETRY_AFTER)
            .filter(|_| matches!(status.as_u16(), 429 | 503))
            .cloned();
        let text = upstream::read_bounded(reply, ERROR_BODY_LIMIT)
            .await
            .map_err(|error| failed(name, &error))?;
        let error = upstream::own_error(status, &text);
        return Err(match wait {
            Some(wait) => error.with_retry_after(wait),
            None => error,
        });
    }
    let streamed = reply
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/event-stream"));
    Ok(Fetched { reply, streamed })
}

/// The 502 for a request that failed: `upstream_connect` when no
/// connection could be made, else `upstream_transport` (S-16.21).
fn failed(name: &str, error: &reqwest::Error) -> ApiError {
    if error.is_connect() {
        return unreachable(name, &causes(error));
    }
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        ErrorType::Server,
        "upstream_transport",
        format!(
            "could not reach the provider for model {name}: {}",
            causes(error)
        ),
    )
}

/// The 502 `upstream_connect` with `detail` (S-16.21).
fn unreachable(name: &str, detail: &str) -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        ErrorType::Server,
        "upstream_connect",
        format!("could not reach the provider for model {name}: {detail}"),
    )
}
