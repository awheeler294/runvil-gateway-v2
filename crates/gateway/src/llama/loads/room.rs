//! Making room for a load (S-10.11): a split of [`super`] (its file would
//! pass 500 lines).

use axum::http::StatusCode;

use super::{Loads, MAX_LOADED_MODELS, error, stop};
use crate::http::error::{ApiError, ErrorType};
use crate::library::hide::public_name;

impl Loads {
    /// Unloads other models until `name` has room (S-10.11), adding their
    /// public names to `evicted`; or the refusal when none can go.
    pub(super) async fn make_room(
        &self,
        name: &str,
        evicted: &mut Vec<String>,
    ) -> Result<(), ApiError> {
        let models = &self.loader.models;
        while models.occupying(name) >= MAX_LOADED_MODELS {
            let Some((other, server)) = models.evict(name) else {
                return Err(error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    ErrorType::Server,
                    "model_busy",
                    format!(
                        "cannot load `{name}`: {MAX_LOADED_MODELS} model(s) may be loaded at once and all are busy; try again shortly"
                    ),
                )
                .retry_after());
            };
            tracing::info!("unloading model \"{other}\" to make room for \"{name}\"");
            stop(server).await;
            evicted.push(public_name(&other));
        }
        Ok(())
    }
}
