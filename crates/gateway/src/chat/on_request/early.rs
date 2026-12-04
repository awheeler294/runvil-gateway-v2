//! A streamed request that waits for its model's load (S-10.2): the load
//! and the send both happen inside the future of the early stream (S-8.2),
//! so the stream, with its keep-alives, starts while the load runs and every
//! failure after that (the first-word limit S-8.5, a stopping Gateway S-8.7,
//! a failed load, S-10.28) is the route's own error event.

use std::sync::Arc;

use axum::response::Response;
use serde_json::{Map, Value};
use tokio::time::Instant;

use super::super::limits::Clock;
use super::super::stream::Shape;
use super::super::{Ask, body, completions, llama_routes, named_as, ready, upstream};
use super::wait;
use crate::http::Gate;
use crate::http::error::ApiError;
use crate::library::Library;
use crate::library::hide::public_name;
use crate::llama::loads::Loads;
use crate::llama::models::{Models, Upstream};
use crate::llama::words::Words;

/// A request that streams, owned, so that it can wait inside a future.
#[derive(Debug)]
pub(in crate::chat) enum Held {
    /// A chat.
    Chat(Map<String, Value>),
    /// An old-style completion.
    Completions(Map<String, Value>),
    /// A `POST` to a path, on a route that streams.
    Post(&'static str, Map<String, Value>, Shape),
}

impl Held {
    /// `ask` owned, when it asks for a stream (`"stream": true` on a route
    /// that streams, S-8.2).
    pub(in crate::chat) fn of(ask: Ask<'_>) -> Option<Self> {
        let streams =
            |request: &Map<String, Value>| request.get("stream") == Some(&Value::Bool(true));
        match ask {
            Ask::Chat(request) if streams(request) => Some(Self::Chat(request.clone())),
            Ask::Completions(request) if streams(request) => {
                Some(Self::Completions(request.clone()))
            }
            Ask::Post(path, request, Some(shape)) if streams(request) => {
                Some(Self::Post(path, request.clone(), shape))
            }
            _ => None,
        }
    }

    /// The request, as the routes ask it.
    fn ask(&self) -> Ask<'_> {
        match self {
            Self::Chat(request) => Ask::Chat(request),
            Self::Completions(request) => Ask::Completions(request),
            Self::Post(path, request, shape) => Ask::Post(path, request, Some(*shape)),
        }
    }
}

/// What is sent to `name`'s model server at `upstream` for `ask` (S-4.2,
/// S-5.13): the path, and the body of a `POST`.
pub(in crate::chat) enum Sent {
    /// A `POST`.
    Post(&'static str, Map<String, Value>),
    /// A `GET`.
    Get(&'static str),
}

/// What `ask` sends to `name`'s model server `upstream`.
pub(in crate::chat) fn sent(
    models: &Models,
    name: &str,
    ask: Ask<'_>,
    (upstream, own_parallel): (&Upstream, Option<bool>),
    words: Option<&Words>,
) -> Sent {
    let started_as = crate::llama::server::command::server_name(name);
    let context = models
        .serving()
        .into_iter()
        .find(|(serving, ..)| serving == name)
        .and_then(|(_, context, _)| context);
    match ask {
        Ask::Chat(request) => Sent::Post(
            "/v1/chat/completions",
            body::build(
                request,
                (&started_as, own_parallel, context),
                upstream.template.as_ref(),
                words.unwrap_or(&Words::fallback()),
            ),
        ),
        Ask::Completions(request) => Sent::Post(
            completions::PATH,
            completions::body(request, &started_as, context),
        ),
        Ask::Post(path, request, _) => {
            let cleaned = body::cleaned(
                path,
                request,
                &started_as,
                words.unwrap_or(&Words::fallback()),
            );
            Sent::Post(
                path,
                cleaned.unwrap_or_else(|| llama_routes::passed(request, &started_as)),
            )
        }
        Ask::Get(path) => Sent::Get(path),
    }
}

/// The control words of the model `name` for `ask` (S-5.23), only a chat
/// (and a Messages or Responses request, S-5.32) needs them: built on the model's first chat from its file and its
/// template, then kept with its server. When the file could not be read in
/// time they are built without it and not kept.
pub(in crate::chat) async fn words_of(
    library: &Arc<Library>,
    name: &str,
    ask: Ask<'_>,
    upstream: &Upstream,
) -> Option<Arc<Words>> {
    let cleaned = matches!(ask, Ask::Post(path, ..) if body::is_cleaned(path));
    if !matches!(ask, Ask::Chat(_)) && !cleaned {
        return None;
    }
    if let Some(words) = upstream.words.get() {
        return Some(words);
    }
    let template = upstream
        .template
        .as_ref()
        .map(|template| template.text.as_str());
    match Arc::clone(library).control_source(name).await {
        Ok(source) => Some(
            upstream
                .words
                .get_or_build(|| Words::of(source.as_ref(), template)),
        ),
        Err(_) => Some(Arc::new(Words::of(None, template))),
    }
}

/// The answer to `held`, which names the model `name` that must first be
/// loaded: an early stream (S-8.2) whose future loads it and then asks its
/// model server. The first-word clock started at `started`; the wait is
/// dropped with the stream, so a load only this request waited for is
/// abandoned (S-1.19).
pub(in crate::chat) async fn send(
    gate: &Gate,
    name: &str,
    held: Held,
    started: Instant,
) -> Result<Response, ApiError> {
    let shown = public_name(name);
    let reach = format!("llama-server for model {shown}");
    let clock = Clock::start(gate.chat.limits(), started);
    let shape = held.ask().shape().unwrap_or(Shape::Chat);
    let (loads, models): (Arc<Loads>, Models) = (Arc::clone(&gate.loads), gate.models.clone());
    let library = Arc::clone(&gate.library);
    let client = gate.chat.client.clone();
    let (owned, waited) = (name.to_owned(), clock.clone());
    let fetching = async move {
        let fetched = async {
            wait(&loads, &waited, &owned).await?;
            super::installing(&loads, &models, &owned)?;
            let (upstream, own_parallel) = ready(&models, &owned)?;
            let words = words_of(&library, &owned, held.ask(), &upstream).await;
            let (request, chat) = match sent(
                &models,
                &owned,
                held.ask(),
                (&upstream, own_parallel),
                words.as_deref(),
            ) {
                Sent::Post(path, body) => (
                    upstream::post_to(&client, &upstream, path, &body),
                    upstream::is_chat(path),
                ),
                Sent::Get(path) => (upstream::get_to(&client, &upstream, path), false),
            };
            let request = request.bearer_auth(&upstream.key);
            upstream::within(upstream::fetch_now(request, shown, chat), waited.clone()).await
        }
        .await;
        fetched.map_err(|error| named_as(error, &owned))
    };
    upstream::relay_reply(fetching, (true, shape), clock, reach).await
}

#[cfg(test)]
#[path = "early-tests.rs"]
mod tests;
