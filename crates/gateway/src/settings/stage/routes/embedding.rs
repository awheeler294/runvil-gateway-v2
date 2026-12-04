//! S-15.39 step 2: before a staged edit that changes `[local]
//! embedding_model` to another name than the default is staged, the name
//! is verified on Hugging Face, unless the request carries `"force":
//! true` beside `config`. It runs before the edits lock is taken (it asks
//! over the network), for `PUT /admin/config` only: S-15.39 names the
//! staging request's `force` (S-2.7), which only that route takes. Step 1
//! (the shape) is a problem of S-2.4, checked as the edit is staged.

use axum::http::StatusCode;
use serde_json::Value;

use super::write::STAGE_WAIT;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::llama::helper::{Names, name_problem};
use crate::settings::stage::files;

/// The embedding model `[local]` names in the staged file when there is
/// one, else in the settings file.
fn current(settings_file: &std::path::Path) -> Option<String> {
    let text = match files::read_next(settings_file) {
        Ok(Some(staged)) => staged,
        _ => std::fs::read_to_string(settings_file).ok()?,
    };
    let table: toml::Table = text.parse().ok()?;
    table
        .get("local")?
        .get("embedding_model")?
        .as_str()
        .map(|name| name.trim().to_owned())
}

/// The refusal for a name that could not be verified.
fn unverified(message: String) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorType::InvalidRequest,
        "embedding_model_unverified",
        message,
    )
}

/// Verifies the embedding model the staging request `body` chooses, as
/// S-15.39's step 2 says; `Ok` when it chooses none, the default, the
/// choice already staged or in the file, or carries `force`. A body or a
/// name staging will refuse itself (S-2.7, step 1) passes here.
pub(super) async fn verify(gate: &Gate, body: &[u8]) -> Result<(), ApiError> {
    let Ok(sent) = serde_json::from_slice::<Value>(body) else {
        return Ok(());
    };
    if sent["force"] == Value::Bool(true) {
        return Ok(());
    }
    let Some(name) = sent["config"]["local"]["embedding_model"]
        .as_str()
        .map(str::trim)
    else {
        return Ok(());
    };
    let names = Names::of(Some(name));
    if name_problem(name).is_some() || !names.custom() {
        return Ok(());
    }
    let file = gate.view.settings_file().to_path_buf();
    let already = tokio::task::spawn_blocking(move || current(&file))
        .await
        .ok()
        .flatten();
    if already.as_deref() == Some(name) {
        return Ok(());
    }
    let checked = tokio::time::timeout(STAGE_WAIT, check(gate, name, &names)).await;
    checked.unwrap_or_else(|_| Err(unverified(not_verified(name))))
}

/// The tag check (when the name's repo does not say GGUF) and the files'
/// check.
async fn check(gate: &Gate, name: &str, names: &Names) -> Result<(), ApiError> {
    let repo = name.split(':').next().unwrap_or(name);
    if names.gguf_repo != repo
        && let Some((org, repo)) = repo.split_once('/')
        && !gate.hf.ask_about(None, org, repo).await.embedding
    {
        return Err(unverified(not_verified(name)));
    }
    match gate.loads.resolve(name).await.error {
        None => Ok(()),
        Some(reason) => Err(unverified(reason)),
    }
}

/// S-15.39's message for a name that could not be verified.
fn not_verified(name: &str) -> String {
    format!(
        "Could not verify \"{name}\" as an embedding model on Hugging Face (it may be the wrong model type, gated, or you may be offline)."
    )
}
