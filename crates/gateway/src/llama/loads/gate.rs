//! Loads while llama.cpp is updated or switched (S-13.27): while the
//! llama.cpp job says so, every new load of a local model (by a request,
//! the load route, or the start-up profile) is refused, 503 `model_busy`
//! with `Retry-After: 5`; loads are allowed again as soon as the job ends.
//! Also unloading every local model for an update or switch (S-13.25,
//! S-13.33), and the unload of one known model the unload route shares.

use axum::http::StatusCode;

use super::{Loads, busy, stop};
use crate::http::error::{ApiError, ErrorType};
use crate::llama::models::Unload;

/// S-13.27's words.
pub(crate) const UPDATING: &str = "llama.cpp is being updated; try again shortly";

/// The answer to a load while llama.cpp is updated or switched (S-13.27,
/// S-10.28).
pub(crate) fn updating() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorType::Server,
        "model_busy",
        UPDATING,
    )
    .retry_after()
}

impl Loads {
    /// S-13.27's refusal, while the llama.cpp job refuses loads.
    pub(crate) fn refused(&self) -> Result<(), ApiError> {
        if self.job.loads_refused() {
            Err(updating())
        } else {
            Ok(())
        }
    }

    /// The requests in progress on every local model (S-13.25).
    pub(crate) fn answering(&self) -> usize {
        self.loader.models.answering()
    }

    /// Unloads every local model that is ready or loading (S-13.25,
    /// S-13.33), cutting off replies when `force`, else refused with
    /// `model_busy` at a model answering requests; whether a model server
    /// was stopped. Called once the job refuses loads: a load past that
    /// check holds the room lock until it has begun (S-10.11), so after
    /// waiting for the lock every load has either begun, and is cancelled
    /// here, or will be refused.
    pub(crate) async fn unload_all(&self, force: bool) -> Result<bool, ApiError> {
        drop(self.room.lock().await);
        let mut stopped = false;
        for name in self.loader.models.occupying_names() {
            stopped |= self.unload_known(&name, force).await?;
        }
        Ok(stopped)
    }

    /// Unloads the known model `name` (S-10.8), cancelling its load
    /// (S-10.9); whether a running model server was stopped, a
    /// half-started one included.
    pub(super) async fn unload_known(&self, name: &str, force: bool) -> Result<bool, ApiError> {
        let models = &self.loader.models;
        let mut changes = models.changes();
        let mut stopped = false;
        loop {
            match models.unload(name, force) {
                Unload::Busy(count) => return Err(busy(name, count)),
                Unload::Stop(server) => {
                    tracing::info!("unloading model \"{name}\"");
                    stop(server).await;
                    return Ok(true);
                }
                Unload::Cancel(server) => {
                    tracing::info!("cancelling the load of model \"{name}\"");
                    if let Some(server) = server {
                        stop(server).await;
                        stopped = true;
                    }
                    self.wait_for_load(name, &mut changes).await;
                    stopped |= models.take_cancel_stopped(name);
                }
                Unload::Nothing => return Ok(stopped),
            }
        }
    }

    /// The same loads sharing `job`, for unit tests.
    #[cfg(test)]
    pub(crate) fn with_job(mut self, job: crate::llama::manage::job::Job) -> Self {
        self.job = job;
        self
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use axum::http::header::RETRY_AFTER;

    use super::*;
    use crate::llama::manage::job::{Job, Operation, Start};
    use crate::llama::models::{Models, State};
    use crate::settings::LocalModel;

    /// Loads of `models` sharing `job`, each model a `[[local_model]]`
    /// whose file is missing.
    fn loads(models: &Models, job: &Job) -> Loads {
        let entries = models
            .names()
            .into_iter()
            .map(|name| LocalModel {
                source: format!("C:/missing/{name}.gguf"),
                name,
                context: None,
                thinking: None,
                cache_type_k: None,
                cache_type_v: None,
            })
            .collect();
        let library = Arc::new(
            crate::library::Library::new(PathBuf::new(), entries, models.clone()).unwrap(),
        );
        Loads::for_tests(models.clone(), library).with_job(job.clone())
    }

    fn update() -> Start<'static> {
        Start {
            operation: Operation::Update,
            requested_backend: None,
            from_tag: Some("b1"),
            automatic: false,
        }
    }

    #[tokio::test]
    async fn s13_27_loads_refused_503_during_update() {
        let models = Models::new(["tiny".to_owned()], 0);
        let job = Job::default();
        let loads = Arc::new(loads(&models, &job));
        assert!(loads.refused().is_ok());
        assert!(job.begin(update()));
        assert!(loads.refused().is_ok(), "only once the job says so");
        job.refuse_loads();
        let refused = loads.refused().unwrap_err();
        assert_eq!(refused.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            refused.object(),
            serde_json::json!({"message": UPDATING, "type": "server_error", "code": "model_busy"})
        );
        let answer = refused.into_response();
        assert_eq!(answer.headers()[RETRY_AFTER], "5");
        // The load route is refused too, before anything is begun.
        let route = loads.load("tiny", false, false).await;
        assert_eq!(route.unwrap_err().code(), "model_busy");
        assert_eq!(
            models.state("tiny").map(|(state, _)| state),
            Some(State::Unloaded)
        );
        job.fail(
            "The update failed; the installed build was kept.",
            "no build",
        );
        assert!(loads.refused().is_ok(), "allowed again once the job ends");
    }

    #[test]
    fn s13_27_a_start_up_load_does_not_begin_during_an_update() {
        let models = Models::new(["tiny".to_owned()], 0);
        models.waiting_for_start_up(&["tiny".to_owned()]);
        let job = Job::default();
        let loads = loads(&models, &job);
        assert!(job.begin(update()));
        job.refuse_loads();
        assert!(!loads.begin_start_up("tiny", State::Loading));
        let found = models.find("tiny").unwrap();
        assert_eq!(found.state, State::Unloaded);
        assert!(!found.waiting);
        job.fail(
            "The update failed; the installed build was kept.",
            "no build",
        );
        assert!(loads.begin_start_up("tiny", State::Loading));
    }

    #[tokio::test]
    async fn s13_25_unload_all_stops_loads_and_counts_requests() {
        let models = Models::new(["a".to_owned(), "b".to_owned()], 0);
        let job = Job::default();
        let loads = loads(&models, &job);
        assert_eq!(loads.answering(), 0);
        let first = models.request("a");
        let second = models.request("b");
        assert_eq!(loads.answering(), 2);
        drop((first, second));
        assert_eq!(loads.answering(), 0);
        // A model that failed keeps its state; only ready or loading ones
        // are unloaded.
        models.failed("b", "it failed");
        assert!(!loads.unload_all(false).await.unwrap());
        assert_eq!(
            models.state("b"),
            Some((State::Failed, Some("it failed".to_owned())))
        );
    }
}
