//! `POST /admin/validate-model` (S-9.20, S-9.21): whether a local model
//! would load, without loading, downloading or unloading anything. The
//! model's file gives its fields ([`crate::library::validate`]); the models
//! a load would unload, and whether it would be refused as busy, come from
//! the same plan a load makes ([`super::plan::would_unload`]). The memory
//! estimate's part (`fits`, `estimate`, and S-12's `invalid_gpus`,
//! `invalid_load_settings` and `co_residency_refused`) is feature 13's: the
//! two fields are `null` and the other fields of its body are ignored.
//! For any computer with the key or the sign-in cookie (S-3.4); a key holder
//! sees no path (S-3.9).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::body::read as read_body;
use super::plan::{Refusal, Rules, would_unload};
use super::routes::{ok, read};
use super::{Loads, error};
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::library::hide::{hide_paths, public_name};
use crate::library::target::{Source, Target};
use crate::library::validate::Checked;
use crate::llama::models::State;

/// A validate body (S-9.20), for the OpenAPI document only: the route reads
/// the body itself.
#[derive(Deserialize, JsonSchema)]
#[expect(
    dead_code,
    reason = "for the OpenAPI document only: the route reads the body itself"
)]
#[schemars(description = "The model to check (S-9.20).")]
pub(super) struct ValidateRequest {
    /// The model's name, as list_library gives it.
    pub(crate) model: String,
    /// Count the load as keeping the other models (S-10.12).
    #[serde(default)]
    pub(crate) keep_loaded: bool,
    /// Read and ignored by this version.
    #[serde(default)]
    pub(crate) allow_partial_fit: bool,
    /// Give the model's built-in chat template in the answer.
    #[serde(default)]
    pub(crate) return_chat_template: bool,
}

/// `POST /admin/validate-model`'s answer (S-9.21).
#[derive(Debug, Serialize, JsonSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the fields are the route's JSON fields (S-9.21)"
)]
#[schemars(rename = "ValidatedModel")]
pub(super) struct Validated {
    /// Always true.
    valid: bool,
    /// Always `Model identifier is valid.`.
    message: &'static str,
    /// The model's name as the model lists show it.
    model: String,
    /// Whether it is loaded now.
    loaded: bool,
    /// Always true.
    gguf: bool,
    /// Whether it has a vision part.
    vision: bool,
    /// Whether it is an embedding model.
    embedding: bool,
    /// The header's context length; null when its file is not on the computer.
    native_context: Option<u64>,
    /// The header's block count; null when its file is not on the computer.
    layer_count: Option<u64>,
    /// The block count less the leading dense blocks when it has experts,
    /// else 0; null when its file is not on the computer.
    expert_layer_count: Option<u64>,
    /// Its built-in chat template, only with `return_chat_template`.
    chat_template: Option<String>,
    /// Its quantization, when known.
    quant: Option<String>,
    /// Whether its file is on the computer.
    downloaded: bool,
    /// The memory estimate's verdict: always null in this version.
    fits: Option<bool>,
    /// The memory estimate: always null in this version.
    estimate: Option<Map<String, Value>>,
    /// The models a load would unload, by the names the model lists show.
    would_unload: Vec<String>,
    /// Whether a load now would be refused as busy.
    busy: bool,
}

impl Loads {
    /// The answer for the local model `given` names (S-9.20, S-9.21);
    /// `keep_loaded` and `template` as the body gives them. `paths`: the
    /// caller may see paths (the sign-in cookie).
    async fn validate(
        &self,
        given: &str,
        (keep_loaded, template): (bool, bool),
        paths: bool,
    ) -> Result<Validated, ApiError> {
        let target = self.find(Some(given)).await?;
        let facts = match self.library.validate_facts(&target, template).await {
            Checked::Facts(facts) => facts,
            Checked::NotGguf => return Err(unusable("not_gguf", "is not a GGUF file", &target)),
            Checked::Unreadable => {
                return Err(unusable("model_unreadable", "cannot be read", &target));
            }
        };
        if let (Source::File, None) = (&target.source, &target.file) {
            let reason = format!(
                "model \"{}\": file not found: {}",
                target.name, target.model.source
            );
            return Err(error(
                StatusCode::BAD_REQUEST,
                ErrorType::InvalidRequest,
                "model_file_missing",
                if paths { reason } else { hide_paths(&reason) },
            ));
        }
        let loaded = self
            .loader
            .models
            .state(&target.name)
            .map(|(state, _)| state)
            == Some(State::Ready);
        // Nothing is unloaded when it is loaded; else the plan a load makes.
        let (would_unload, busy) = if loaded {
            (Vec::new(), false)
        } else {
            let loading = self.loading();
            let rules = Rules {
                limit: loading.max_loaded_models,
                co: loading.co_residency,
                keep_loaded,
            };
            match would_unload(self.loader.models.room_slots(&target.name), &rules) {
                Ok(names) => (names.iter().map(|name| public_name(name)).collect(), false),
                Err(Refusal::Busy { .. }) => (Vec::new(), true),
            }
        };
        Ok(Validated {
            valid: true,
            message: "Model identifier is valid.",
            model: public_name(&target.name),
            loaded,
            gguf: true,
            vision: facts.vision,
            embedding: facts.embedding,
            native_context: facts.native_context,
            layer_count: facts.layer_count,
            expert_layer_count: facts.expert_layer_count,
            chat_template: facts.chat_template,
            quant: facts.quant,
            downloaded: facts.downloaded,
            fits: None,
            estimate: None,
            would_unload,
            busy,
        })
    }
}

/// The 400 for a model file that is not usable, naming the model as
/// shown, never its path.
fn unusable(code: &'static str, what: &str, target: &Target) -> ApiError {
    error(
        StatusCode::BAD_REQUEST,
        ErrorType::InvalidRequest,
        code,
        format!("The file of `{}` {what}.", public_name(&target.name)),
    )
}

/// `POST /admin/validate-model` (S-9.20).
pub(super) fn validate_model(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let validated = async {
            let (bytes, cookie) = read(request).await?;
            let (model, flags, _) = read_body(
                &bytes,
                &["keep_loaded", "allow_partial_fit", "return_chat_template"],
            )?;
            let alias = gate.library.alias_model(&model);
            let online = |name: &str| gate.chat.providers.has(name);
            if online(&model) || alias.as_deref().is_some_and(online) {
                return Err(ApiError::new(
                    StatusCode::BAD_REQUEST,
                    ErrorType::InvalidRequest,
                    "model_not_local",
                    format!("`{model}` is an online model; there is nothing to load"),
                ));
            }
            let flag = |at: usize| flags.get(at).copied().unwrap_or_default();
            gate.loads
                .validate(&model, (flag(0), flag(2)), cookie)
                .await
        };
        match validated.await {
            Ok(body) => ok(&body),
            Err(error) => error.into_response(),
        }
    })
}
