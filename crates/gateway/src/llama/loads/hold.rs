//! Holding loads back while a model's files are removed from disk
//! (S-19.24): the model is unloaded, not forced, and no new load begins
//! until the removal is done, so no model server opens its files meanwhile.

use axum::http::StatusCode;
use tokio::sync::MutexGuard;

use super::{Loads, error};
use crate::http::error::{ApiError, ErrorType};
use crate::llama::models::State;

/// How many times the model is unloaded when it is loaded again each time.
const TRIES: usize = 3;

impl Loads {
    /// Unloads the model named exactly `name`, not forced (S-19.24), and
    /// holds back every new load until the guard is dropped; refused with
    /// 409 `model_busy` while it answers requests (S-10.28), or when it is
    /// loaded again each time it is unloaded.
    pub(crate) async fn unloaded_and_held(
        &self,
        name: &str,
    ) -> Result<MutexGuard<'_, ()>, ApiError> {
        for _ in 0..TRIES {
            self.unload(name, false).await?;
            // Loads begin only under this lock (S-10.11).
            let room = self.room.lock().await;
            let state = self.loader.models.state(name).map(|(state, _)| state);
            if !matches!(
                state,
                Some(State::Ready | State::Loading | State::Downloading)
            ) {
                return Ok(room);
            }
        }
        Err(error(
            StatusCode::CONFLICT,
            ErrorType::InvalidRequest,
            "model_busy",
            format!("`{name}` was loaded again while it was being removed; try again"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::library::Library;
    use crate::library::found::tests::download;
    use crate::llama::loads::Loads;
    use crate::llama::models::Models;
    use crate::llama::scratch::Scratch;

    #[tokio::test]
    async fn s19_24_loads_wait_while_a_model_is_removed() {
        let scratch = Scratch::new("hold-loads");
        let models_dir = scratch.join("models");
        download(
            &models_dir,
            ("acme", "Tiny-GGUF", "Q8_0"),
            &[("Tiny-Q8_0.gguf", b"weights")],
            None,
            true,
        );
        let models = Models::new(Vec::<String>::new(), 0);
        let library = Arc::new(Library::new(models_dir, Vec::new(), models.clone()).unwrap());
        let loads = Loads::for_tests(models, library);
        let held = loads
            .unloaded_and_held("acme/Tiny-GGUF:Q8_0")
            .await
            .unwrap();
        assert!(loads.room.try_lock().is_err(), "no load begins meanwhile");
        drop(held);
        assert!(loads.room.try_lock().is_ok());
        let refused = loads
            .unloaded_and_held("acme/Other:Q8_0")
            .await
            .unwrap_err();
        assert_eq!(refused.object()["code"], "model_not_found");
    }
}
