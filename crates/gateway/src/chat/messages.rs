//! Anthropic Messages, `POST /v1/messages` (S-4.6), and their token count,
//! `POST /v1/messages/count_tokens` (S-4.7).
//!
//! Before anything else, `system` turns inside `messages` are moved
//! ([`system`], S-5.7), for local and online models alike. The model is
//! then chosen as a chat's is (S-4.1). An online model's request goes to
//! its `anthropic` connection in Anthropic's own format
//! ([`super::online`], S-16.14). For a local model, S-5.4's checks come
//! first ([`checks`]), before anything is loaded; a count's picture links
//! become a 1×1 PNG ([`swap`], S-14.12; pictures on `/v1/messages` pass as
//! they are until feature 19). The body is then passed to the model
//! server's own route as S-4.2 says, the Gateway's fields removed and
//! `thinking` as sent (S-6.13). A Messages stream ends well at
//! `message_stop` (the conductor's ruling for 19.13); the count is never
//! streamed and takes no request slot. Every answer that is not 2xx, and
//! every error event, is in Anthropic's shape ([`errors`], S-4.8).

mod checks;
mod errors;
mod routes;
mod swap;
mod system;

use axum::extract::Request;
use axum::response::Response;
use serde_json::{Map, Value};

use super::choose::Chosen;
use super::online::{self, Route};
use super::stream::Shape;
use super::{Ask, chosen, held, read_object, relayed};
use crate::http::Gate;
use crate::http::error::ApiError;
use crate::http::registry::Credential;
use crate::library::names::Forms;
use crate::log::monitor::Recording;

pub(super) use errors::{early_event, own_event, response, stream_event};
pub(in crate::chat) use routes::{COUNT_PATH, PATH};

/// The answer to an Anthropic Messages `request`, `keyless` when the
/// caller came in by loopback trust alone, `forgiving` when it may use
/// forgiving names; `recording` learns the local model chosen.
pub(super) async fn answer(
    gate: &Gate,
    (keyless, forgiving): (bool, bool),
    mut request: Map<String, Value>,
    recording: Option<&Recording>,
) -> Result<Response, ApiError> {
    system::moved(&mut request);
    let name = match chosen(gate, &request, forgiving, Forms::Aliases)? {
        Chosen::Local(name) => name,
        Chosen::Online(name) => {
            let started = tokio::time::Instant::now();
            let route = Route::Native(PATH);
            return online::answer(&gate.chat, &name, request, keyless, started, route).await;
        }
    };
    if let Some(recording) = recording {
        recording.chose_local(&name);
    }
    super::checks::kind(gate, &name)?;
    checks::check(&request, false)?;
    // In progress from the moment its model is chosen (S-10.10).
    let in_progress = gate.models.request(&name);
    let asked = Ask::Post(PATH, &request, Some(Shape::Messages));
    let response = relayed(gate, &name, asked).await?;
    Ok(held(response, in_progress))
}

/// Answers `POST /v1/messages/count_tokens` (S-4.7), its errors in
/// Anthropic's shape.
pub(super) async fn count_tokens(gate: &Gate, request: Request) -> Response {
    let credential = request.extensions().get::<Credential>().copied();
    let keyless = credential == Some(Credential::Nothing);
    let forgiving = super::llama_routes::with_key(credential);
    let answer = async {
        let mut body = read_object(request).await?;
        system::moved(&mut body);
        let name = match chosen(gate, &body, forgiving, Forms::Aliases)? {
            Chosen::Local(name) => name,
            Chosen::Online(name) => {
                let started = tokio::time::Instant::now();
                let route = Route::Native(COUNT_PATH);
                return online::answer(&gate.chat, &name, body, keyless, started, route).await;
            }
        };
        super::checks::kind(gate, &name)?;
        checks::check(&body, true)?;
        swap::swapped(&mut body)?;
        // In progress while it runs, with no request slot (S-4.2, S-10.10).
        let in_progress = gate.models.request(&name);
        let response = relayed(gate, &name, Ask::Post(COUNT_PATH, &body, None)).await?;
        Ok::<_, ApiError>(held(response, in_progress))
    };
    answer.await.unwrap_or_else(response)
}

#[cfg(test)]
#[path = "messages-tests.rs"]
mod tests;
