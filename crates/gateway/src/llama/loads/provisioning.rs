//! Loads while there is no model server program (S-1.4, S-13.41): a load
//! waits while start-up still looks for the program (S-1.1 step 6); while
//! the automatic llama.cpp install runs (step 7) it is answered at once,
//! 503 `model_provisioning` with `Retry-After: 5`; once the look or the
//! install has ended, it fails with the reason there is no program. And
//! the help of the program in use, for `GET /admin/llama/options`
//! (S-11.14), which never waits for one.

use std::path::PathBuf;
use std::sync::Arc;

use axum::http::StatusCode;

use super::Loads;
use crate::http::error::{ApiError, ErrorType};
use crate::llama::help::{self, Help};

/// S-13.41's words for a load during the automatic install.
pub(crate) const INSTALLING: &str = "llama.cpp is being installed; try again shortly";

/// The answer to a load during the automatic install (S-13.41, C-11.3).
pub(crate) fn installing() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorType::Server,
        "model_provisioning",
        INSTALLING.to_owned(),
    )
    .retry_after()
}

/// Why a load has no program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoProgram {
    /// The automatic install is running.
    Installing,
    /// There is none: the reason (S-1.4).
    Missing(String),
}

impl Loads {
    /// The help of the model server program in use, read as loads read it
    /// (S-11.13: once per program file, 10-second limit), on a thread that
    /// may block; unread when start-up has found no program or has not yet
    /// looked (S-11.14). Never waits for start-up or an install.
    pub(crate) async fn help_now(&self) -> Arc<Help> {
        let Some(Ok(program)) = self.program.borrow().clone() else {
            return Arc::new(Help::unread());
        };
        let loader = Arc::clone(&self.loader);
        tokio::task::spawn_blocking(move || {
            loader
                .help
                .get(&program, |program| help::read(program, help::HELP_LIMIT))
        })
        .await
        .unwrap_or_else(|_| Arc::new(Help::unread()))
    }

    /// Whether the automatic llama.cpp install is running (S-13.41).
    pub(crate) fn installing(&self) -> bool {
        self.job.automatic_install_running()
    }

    /// The model server program once start-up has looked for it, or why a
    /// load gets none (S-1.4, S-13.41).
    pub(super) async fn program(&self) -> Result<PathBuf, NoProgram> {
        let mut found = self.program.subscribe();
        let mut job = self.job.changes();
        loop {
            if let Some(program) = found.borrow_and_update().clone() {
                return program.map_err(NoProgram::Missing);
            }
            job.borrow_and_update();
            if self.installing() {
                return Err(NoProgram::Installing);
            }
            let changed = tokio::select! {
                changed = found.changed() => changed,
                changed = job.changed() => changed,
            };
            if changed.is_err() {
                return Err(NoProgram::Missing("the Gateway is stopping".to_owned()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::llama::manage::job::{Job, Operation, Start};
    use crate::llama::models::Models;

    fn loads() -> Arc<Loads> {
        let models = Models::new(["tiny".to_owned()], 0);
        let library = Arc::new(
            crate::library::Library::new(PathBuf::new(), Vec::new(), models.clone()).unwrap(),
        );
        Arc::new(Loads::for_tests(models, library))
    }

    fn job(loads: &Loads) -> &Job {
        &loads.job
    }

    #[tokio::test]
    async fn s13_41_a_load_waiting_for_the_look_is_answered_once_the_install_runs() {
        let loads = loads();
        let waiting = tokio::spawn({
            let loads = Arc::clone(&loads);
            async move { loads.program().await }
        });
        tokio::task::yield_now().await;
        assert!(job(&loads).begin(Start {
            operation: Operation::Install,
            requested_backend: Some("auto"),
            from_tag: None,
            automatic: true,
        }));
        assert_eq!(waiting.await.unwrap(), Err(NoProgram::Installing));
        assert!(loads.installing());
        let error = installing();
        assert_eq!(error.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(error.code(), "model_provisioning");
        assert_eq!(error.object()["message"], INSTALLING);
        // A failed install: loads fail with its reason (S-1.4).
        job(&loads).fail("The automatic llama.cpp install failed.", "no build");
        loads.program_found(Err("no program because".to_owned()));
        assert_eq!(
            loads.program().await,
            Err(NoProgram::Missing("no program because".to_owned()))
        );
    }

    #[tokio::test]
    async fn s1_4_an_install_from_the_route_does_not_refuse_loads() {
        let loads = loads();
        assert!(job(&loads).begin(Start {
            operation: Operation::Install,
            requested_backend: Some("auto"),
            from_tag: None,
            automatic: false,
        }));
        assert!(!loads.installing());
        loads.program_found(Ok(PathBuf::from("llama-server.exe")));
        assert_eq!(loads.program().await, Ok(PathBuf::from("llama-server.exe")));
    }
}
