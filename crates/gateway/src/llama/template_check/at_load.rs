//! The check before every load (S-11.21): the `chat_template` a load of a
//! model would use ([`crate::llama::options::template_used`]) is checked
//! by S-11.20 before any model is unloaded to make room and before the
//! model server is started; one that fails refuses the load and leaves the
//! model's state as it was (S-10.28).
//!
//! The load route and a request's load answer 400 `invalid_chat_template`
//! ([`allowed`]); the start-up profile logs the refusal at error level and
//! goes on with the next model ([`crate::download::start_up_models`]).
//! Templates named in `extra_args`, `chat_template_file` and the model
//! file's own are the model server's to read, and are not checked.

use axum::http::StatusCode;

use crate::http::error::{ApiError, ErrorType};
use crate::llama::options::template_used;
use crate::settings::LocalModel;

/// The check, on this thread: `Err` with S-11.21's message
/// `The chat template given for '<model>' can't be used: Line <n>: ...`.
pub(crate) fn before_load(model: &LocalModel) -> Result<(), String> {
    let Some(template) = template_used(model) else {
        return Ok(());
    };
    super::check(template).map_err(|problem| {
        format!(
            "The chat template given for '{}' can't be used: {problem}",
            model.name
        )
    })
}

/// The check on a blocking task, so it never holds up other requests
/// (S-11.20): the refusal is 400 `invalid_chat_template`.
pub(crate) async fn allowed(model: &LocalModel) -> Result<(), ApiError> {
    if template_used(model).is_none() {
        return Ok(());
    }
    let model = model.clone();
    let checked = tokio::task::spawn_blocking(move || before_load(&model))
        .await
        .map_err(|error| format!("the chat template could not be checked ({error})"))
        .and_then(|checked| checked);
    checked.map_err(|message| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            ErrorType::InvalidRequest,
            "invalid_chat_template",
            message,
        )
    })
}

#[cfg(test)]
#[path = "at_load-tests.rs"]
mod tests;
