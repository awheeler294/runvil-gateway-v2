//! A repo's model card for the Settings page (S-17.14):
//! `GET <[hf] base_url>/<owner>/<name>/raw/main/README.md`, answered 200 as
//! `text/markdown; charset=utf-8` and cut at 1 MiB, or 404 with an empty
//! body when the repo has no card. The page cleans it before showing it
//! (S-3.14); the Gateway passes the text on as it is, with S-3.13's browser
//! protections and `nosniff`, so a browser opening it directly never runs
//! it. Hugging Face's refusals and silence are answered as the search's
//! (S-17.13, C-11.2), within the same 30 seconds.

use std::time::Duration;

use axum::body::Body;
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;

use super::upstream::{Purpose, ask, broke_off, protect, refusal, within};
use crate::download::hub::{self, Hub, read_at_most};
use crate::http::error::ApiError;

/// The longest card passed on, in bytes; a longer one is cut there
/// (S-17.14).
pub(super) const MAX_CARD: usize = 1_048_576;

/// The card's media type (S-17.14).
const MARKDOWN: &str = "text/markdown; charset=utf-8";

/// The header Hugging Face names a refusal's kind in.
const ERROR_CODE: &str = "x-error-code";

/// The model card at `url` within `limit`, cut at `max` bytes; or the
/// answer for no card, or the error answer.
pub(super) async fn card(hub: &Hub, url: &str, limit: Duration, max: usize) -> Response {
    within(limit, Purpose::Card, fetch(hub, url, max)).await
}

/// The call itself.
async fn fetch(hub: &Hub, url: &str, max: usize) -> Result<Response, ApiError> {
    let response = ask(hub, url).await?;
    let status = response.status();
    if status == StatusCode::NOT_FOUND && no_such_file(response.headers().get(ERROR_CODE)) {
        return Ok(answer(StatusCode::NOT_FOUND, Vec::new(), None));
    }
    if !status.is_success() {
        return Err(refusal(response).await);
    }
    let body = match read_at_most(response, max).await {
        Ok(hub::Body::Whole(body) | hub::Body::Cut(body)) => body,
        Err(reason) => return Err(broke_off(&reason)),
    };
    Ok(answer(StatusCode::OK, body, Some(MARKDOWN)))
}

/// Whether Hugging Face's `code` says the repo has no such file
/// (`EntryNotFound`), which for the card means the repo has none; a
/// missing repo or revision is a refusal like any other.
fn no_such_file(code: Option<&HeaderValue>) -> bool {
    code.is_some_and(|code| code.as_bytes() == b"EntryNotFound")
}

/// The Gateway's own answer: `status`, `body`, its `content_type` when
/// there is one, and the browser protections.
fn answer(status: StatusCode, body: Vec<u8>, content_type: Option<&'static str>) -> Response {
    let mut answer = Response::new(Body::from(body));
    *answer.status_mut() = status;
    if let Some(content_type) = content_type {
        answer
            .headers_mut()
            .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    }
    protect(&mut answer);
    answer
}

#[cfg(test)]
#[path = "readme-tests.rs"]
mod tests;
