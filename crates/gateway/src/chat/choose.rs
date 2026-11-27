//! The model a chat request chooses (S-4.1): its `model` matched as
//! section 9 says ([`Matcher`], the forms S-9.11 gives the model-round
//! routes: exact names, aliases and public names, then forgiving names for
//! requests with the key or the sign-in cookie), against the models the
//! Gateway already knows, reading nothing from disk (decision 505); with
//! no `model`, the only model a request could name, else the only one
//! running.

use axum::http::StatusCode;
use serde_json::{Map, Value};

use crate::http::error::{ApiError, ErrorType};
use crate::library::forgiving::Keyed;
use crate::library::names::{Forms, Matcher, Reached, missing};
use crate::llama::models::Models;
use crate::settings::alias::Alias;

/// The model a request chooses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Chosen {
    /// A local model, by its own name, which is what goes on (S-9.10).
    Local(String),
    /// An online model, by its name (section 16).
    Online(String),
}

/// What a name is matched against: every local model's name in the
/// library's order (the states' other models after them), the online
/// models' names, the aliases in effect, and the library's keys for
/// forgiving names when the caller may use them (S-9.11).
pub(crate) type Known<'a> = (&'a [String], &'a [String], &'a [Alias], Option<&'a [Keyed]>);

/// The model `request` names among `known` (S-4.1, S-9.10), the states
/// `models` saying which are loaded and running; the log says which model
/// another name matched.
pub(crate) fn choose(
    models: &Models,
    (local, online, aliases, forgiving): Known<'_>,
    request: &Map<String, Value>,
) -> Result<Chosen, ApiError> {
    let loaded = |name: &str| models.is_ready(name);
    let matcher = Matcher {
        local,
        online,
        aliases,
        loaded: &loaded,
        code: &|_| None,
        forgiving,
    };
    match request.get("model") {
        Some(Value::String(name)) => {
            let reached = matcher.reach(name, Forms::Aliases);
            let chosen = match &reached {
                Reached::Local(found) => Chosen::Local(found.clone()),
                Reached::Online(found) => Chosen::Online(found.clone()),
                Reached::QuantMissing(quant) => {
                    return Err(ApiError::new(
                        StatusCode::NOT_FOUND,
                        ErrorType::InvalidRequest,
                        "model_not_found",
                        quant.message(),
                    ));
                }
                Reached::Dangling(_) | Reached::Nothing => {
                    return Err(ApiError::new(
                        StatusCode::NOT_FOUND,
                        ErrorType::InvalidRequest,
                        "model_not_found",
                        format!("The model `{}` does not exist.", missing(name, &reached)),
                    ));
                }
            };
            let (Chosen::Local(found) | Chosen::Online(found)) = &chosen;
            if found != name {
                tracing::info!("model \"{name}\" matched model \"{found}\"");
            }
            Ok(chosen)
        }
        None | Some(Value::Null) => {
            if local.len() + online.len() == 1 {
                if let Some(only) = local.first() {
                    return Ok(Chosen::Local(only.clone()));
                }
                if let Some(only) = online.first() {
                    return Ok(Chosen::Online(only.clone()));
                }
            }
            let mut running = models.running();
            match running.len() {
                1 => Ok(Chosen::Local(running.remove(0))),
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

#[cfg(test)]
#[path = "choose-tests.rs"]
mod tests;
