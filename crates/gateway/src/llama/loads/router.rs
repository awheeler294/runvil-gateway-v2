//! llama-server's router routes for loading and unloading (S-4.13):
//! `POST /models/load` and `POST /models/unload`, signed up in [`routes`].
//!
//! They load and unload by the same rules as the Gateway's own load and
//! unload routes (S-10.5, S-10.8), with those routes' errors (S-10.28):
//! the same load path, waiting the same way, calls for one model in the
//! order they began, and an unload ending the calls under way. The load
//! reads only `model` (the conductor's ruling 6), so it is a plain load
//! route call that gives no load settings: its graphics-card layers are
//! fitted (S-11.7). A download it makes uses the caller's
//! `X-Runvil-HF-Token` header (S-10.30). The unload reads `model` and
//! `force`. A model may be named by its location code (S-3.11). Both
//! answer the model's public name (S-9.9), for every caller.

mod routes;

use std::sync::Arc;

use axum::extract::Request;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Map;

use super::Loads;
use super::body::{parse, settings};
use super::routes::{read, whose};
use crate::chat::online::not_local;
use crate::http::Gate;
use crate::http::error::ApiError;
use crate::library::hide::public_name;

/// `POST /models/load`'s body (S-4.13), for the OpenAPI document only:
/// [`load`] reads the body itself.
#[derive(Deserialize, JsonSchema)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
#[schemars(description = "The model to load (S-4.13).")]
pub(crate) struct RouterLoadRequest {
    /// The model's name; any other field is ignored.
    pub(crate) model: String,
}

/// The answer of `POST /models/load` and `POST /models/unload` (S-4.13).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "RouterDone")]
pub(crate) struct Done {
    /// Always true.
    success: bool,
    /// The model's public name.
    model: String,
}

impl Done {
    /// Done with the model named `name`.
    fn with(name: &str) -> Self {
        Self {
            success: true,
            model: public_name(name),
        }
    }
}

/// `POST /models/load` (S-4.13): as `POST /admin/load-model` with only
/// `model` (S-10.5).
pub(crate) async fn load(gate: Arc<Gate>, request: Request) -> Result<Done, ApiError> {
    let loads: &Arc<Loads> = &gate.loads;
    let whose = whose(&request)?;
    let (bytes, _) = read(request).await?;
    let (model, _) = parse(&bytes, &[])?;
    if gate.chat.providers.has(&model) {
        return Err(not_local(&model, true));
    }
    let loaded = loads
        .load_calling(&model, (false, whose), (settings(&Map::new()), false))
        .await?;
    Ok(Done::with(&loaded.name))
}

/// `POST /models/unload` (S-4.13): as `POST /admin/unload-model` (S-10.8).
pub(crate) async fn unload(gate: Arc<Gate>, request: Request) -> Result<Done, ApiError> {
    let loads: &Arc<Loads> = &gate.loads;
    let (bytes, _) = read(request).await?;
    let (model, flags) = parse(&bytes, &["force"])?;
    if gate.chat.providers.has(&model) {
        return Err(not_local(&model, true));
    }
    let force = flags.first().copied().unwrap_or_default();
    let (name, _) = loads.unload(&model, force).await?;
    Ok(Done::with(&name))
}

#[cfg(test)]
#[path = "router-tests.rs"]
mod tests;
