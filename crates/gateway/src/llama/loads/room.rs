//! Making room for a load (S-10.11, S-10.12): a split of [`super`] (its
//! file would pass 500 lines). What gives way is worked out by
//! [`super::plan`] over the models that occupy room. A load that cannot
//! have room is refused before anything is unloaded; once that first plan
//! has passed, the models are taken out of service one at a time, the next
//! step chosen again after each, so a model that began answering meanwhile
//! is spared, and the load then goes ahead rather than refuse with a model
//! already gone.

use axum::http::StatusCode;

use super::plan::{Next, Refusal, Rules, next, would_unload};
use super::{Loads, error, stop};
use crate::http::error::{ApiError, ErrorType};
use crate::library::hide::public_name;

/// The error for a refusal (S-10.11) of loading `name`.
fn refused(name: &str, refusal: Refusal) -> ApiError {
    let Refusal::Busy { limit } = refusal;
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorType::Server,
        "model_busy",
        format!(
            "cannot load `{name}`: {limit} model(s) may be loaded at once and all are busy; try again shortly"
        ),
    )
    .retry_after()
}

impl Loads {
    /// Unloads other models until `name` has room (S-10.11, S-10.12),
    /// adding their public names to `evicted`; or the refusal, with nothing
    /// unloaded. `keep_loaded` is the load's own ask.
    pub(super) async fn make_room(
        &self,
        name: &str,
        keep_loaded: bool,
        evicted: &mut Vec<String>,
    ) -> Result<(), ApiError> {
        self.make_room_stepping(name, keep_loaded, evicted, &mut || {})
            .await
    }

    /// [`Self::make_room`], calling `between` after each model is chosen
    /// and before it is unloaded, where unit tests change the models.
    pub(super) async fn make_room_stepping(
        &self,
        name: &str,
        keep_loaded: bool,
        evicted: &mut Vec<String>,
        between: &mut (dyn FnMut() + Send),
    ) -> Result<(), ApiError> {
        let models = &self.loader.models;
        // The default embedding helper is never refused for lack of room
        // and never unloads another model (S-10.13).
        if models.helper_layers(name).is_some() {
            return Ok(());
        }
        let loading = self.loading();
        let rules = Rules {
            limit: loading.max_loaded_models,
            co: loading.co_residency,
            keep_loaded,
        };
        // The whole plan first: a refusal unloads nothing (S-10.12).
        would_unload(models.room_slots(name), &rules).map_err(|refusal| refused(name, refusal))?;
        loop {
            // Never refused from here on: what cannot be unloaded any more
            // is left, and the load goes ahead.
            let Next::Unload(other) = next(&models.room_slots(name), &rules) else {
                return Ok(());
            };
            between();
            // `None`: it began answering meanwhile; choose again.
            let Some(server) = models.evict_named(&other) else {
                tokio::task::yield_now().await;
                continue;
            };
            tracing::info!("unloading model \"{other}\" to make room for \"{name}\"");
            stop(server).await;
            evicted.push(public_name(&other));
        }
    }
}

#[cfg(test)]
#[path = "room-tests.rs"]
mod tests;
