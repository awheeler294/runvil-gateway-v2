//! Holding loads back while a model's files are removed from disk
//! (S-19.24): the model is unloaded, not forced, and no new load begins
//! until the removal is done, the start-up profile's included, so no model
//! server opens its files meanwhile. A model still waiting for its start-up
//! load is not removed (OVERNIGHT-DECISIONS.md, entry 57). New loads are
//! also held back while the Gateway's own caches are cleared (S-19.38).

use axum::http::StatusCode;
use std::sync::Arc;

use tokio::sync::OwnedMutexGuard;

use super::{Loads, error};
use crate::http::error::{ApiError, ErrorType};
use crate::llama::models::State;

/// How many times the model is unloaded when it is loaded again each time.
const TRIES: usize = 3;

impl Loads {
    /// Unloads the model named exactly `name`, not forced (S-19.24), and
    /// holds back every new load until the guard is dropped, the start-up
    /// profile's included; refused with 409 `model_busy` while it answers
    /// requests (S-10.28), while it waits for its start-up load (which
    /// would fetch its files again at once), or when it is loaded again
    /// each time it is unloaded.
    pub(crate) async fn unloaded_and_held(
        &self,
        name: &str,
    ) -> Result<OwnedMutexGuard<()>, ApiError> {
        for _ in 0..TRIES {
            self.unload(name, false).await?;
            // Loads begin only under this lock (S-10.11).
            let room = Arc::clone(&self.room).lock_owned().await;
            let found = self.loader.models.find(name);
            if found.as_ref().is_some_and(|found| found.waiting) {
                return Err(error(
                    StatusCode::CONFLICT,
                    ErrorType::InvalidRequest,
                    "model_busy",
                    format!(
                        "`{name}` is waiting for its start-up load; try again once it has loaded"
                    ),
                ));
            }
            let state = found.map(|found| found.state);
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

    /// Holds back every new load, the start-up profile's included, until
    /// the guard is dropped, while the Gateway's own caches are cleared
    /// (S-19.38): no model server begins to use a file meanwhile. Loads
    /// already begun go on; Clear keeps what they use.
    pub(crate) async fn held(&self) -> OwnedMutexGuard<()> {
        Arc::clone(&self.room).lock_owned().await
    }

    /// The start-up profile's load of `name` begins in `first` (S-1.2),
    /// under the same lock as the load routes' (S-10.11), so it never
    /// begins while a model's files are removed; whether it began (a load
    /// route may have begun or ended one first, S-10.4). Waits for that
    /// lock, so it is called off the async threads. While llama.cpp is
    /// updated or switched it does not begin (S-13.27): the model is left
    /// `unloaded`, no longer waiting for its turn.
    pub(crate) fn begin_start_up(&self, name: &str, first: State) -> bool {
        let _room = self.room.blocking_lock();
        if self.refused().is_err() {
            tracing::info!(
                "model \"{name}\": not loaded at start-up, since llama.cpp is being updated"
            );
            self.loader.models.not_waiting(name);
            return false;
        }
        self.loader.models.try_begin(name, first)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use axum::http::StatusCode;

    use crate::library::Library;
    use crate::library::found::tests::download;
    use crate::llama::loads::Loads;
    use crate::llama::models::{Models, State};
    use crate::llama::scratch::Scratch;
    use crate::settings::LocalModel;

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

    #[tokio::test]
    async fn s19_24_a_start_up_load_waits_while_a_model_is_removed() {
        let scratch = Scratch::new("hold-start-up");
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
        let loads = Arc::new(Loads::for_tests(models.clone(), library));
        let held = loads
            .unloaded_and_held("acme/Tiny-GGUF:Q8_0")
            .await
            .unwrap();
        // The start-up profile's turn, on its own thread, as at start-up.
        let turn = {
            let loads = Arc::clone(&loads);
            std::thread::spawn(move || {
                loads.begin_start_up("acme/Tiny-GGUF:Q8_0", State::Downloading)
            })
        };
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!turn.is_finished(), "no start-up load begins meanwhile");
        assert_eq!(
            models.state("acme/Tiny-GGUF:Q8_0").map(|(state, _)| state),
            Some(State::Unloaded)
        );
        drop(held);
        assert!(turn.join().unwrap(), "it begins once the removal is done");
        assert_eq!(
            models.state("acme/Tiny-GGUF:Q8_0").map(|(state, _)| state),
            Some(State::Downloading)
        );
        // A load already begun is not begun twice.
        let again = std::thread::spawn(move || {
            loads.begin_start_up("acme/Tiny-GGUF:Q8_0", State::Downloading)
        });
        assert!(!again.join().unwrap());
    }

    #[tokio::test]
    async fn s19_24_a_model_waiting_for_its_start_up_load_is_not_removed() {
        let scratch = Scratch::new("hold-start-up-waiting");
        let models_dir = scratch.join("models");
        download(
            &models_dir,
            ("acme", "Tiny-GGUF", "Q8_0"),
            &[("Tiny-Q8_0.gguf", b"weights")],
            None,
            true,
        );
        let name = "acme/Tiny-GGUF:Q8_0".to_owned();
        let models = Models::new([name.clone()], 0);
        models.waiting_for_start_up(std::slice::from_ref(&name));
        let library = Arc::new(Library::new(models_dir, Vec::new(), models.clone()).unwrap());
        let loads = Loads::for_tests(models.clone(), library);
        let refused = loads.unloaded_and_held(&name).await.unwrap_err();
        assert_eq!(refused.status(), StatusCode::CONFLICT);
        let refused = refused.object();
        assert_eq!(refused["type"], "invalid_request_error");
        assert_eq!(refused["code"], "model_busy");
        assert_eq!(
            refused["message"],
            "`acme/Tiny-GGUF:Q8_0` is waiting for its start-up load; try again once it has loaded"
        );
        assert!(models.find(&name).unwrap().waiting, "its turn still comes");
        assert!(loads.room.try_lock().is_ok());
        // Once its turn has begun and ended, it may be removed.
        assert!(models.try_begin(&name, State::Loading));
        models.cancelled(&name, false);
        assert!(loads.unloaded_and_held(&name).await.is_ok());
    }

    /// Whether something connects to `listener` within ten seconds; the
    /// connection is closed at once.
    fn asked(listener: &TcpListener) -> bool {
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if listener.accept().is_ok() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[tokio::test]
    async fn s19_24_s10_5_a_load_queued_behind_a_removal_downloads_again() {
        let scratch = Scratch::new("hold-queued-load");
        let models_dir = scratch.join("models");
        let repo_dir = download(
            &models_dir,
            ("acme", "Tiny-GGUF", "Q8_0"),
            &[("Tiny-Q8_0.gguf", b"weights")],
            None,
            true,
        );
        let entry = LocalModel {
            name: "tiny".to_owned(),
            source: "acme/Tiny-GGUF:Q8_0".to_owned(),
            ..LocalModel::default()
        };
        let models = Models::new(["tiny".to_owned()], 0);
        let library =
            Arc::new(Library::new(models_dir.clone(), vec![entry], models.clone()).unwrap());
        let mut loads = Loads::for_tests(models, library);
        // A stand-in Hugging Face that only notes it was asked.
        let hf = TcpListener::bind("127.0.0.1:0").unwrap();
        loads.hub.base_url = format!("http://{}", hf.local_addr().unwrap());
        loads.hub.models_dir = models_dir;
        loads.program_found(Ok(scratch.join("no-llama-server.exe")));
        let loads = Arc::new(loads);
        let held = loads.unloaded_and_held("tiny").await.unwrap();
        let load = tokio::spawn({
            let loads = Arc::clone(&loads);
            async move {
                loads
                    .load_noting("tiny", (false, crate::hf::Whose::Nobody), &|| {})
                    .await
            }
        });
        // The load waits behind the removal, which deletes the files.
        tokio::time::sleep(Duration::from_millis(500)).await;
        fs::remove_dir_all(&repo_dir).unwrap();
        let asked = std::thread::spawn(move || asked(&hf));
        drop(held);
        assert!(load.await.unwrap().is_err());
        assert!(
            asked.join().unwrap(),
            "the load fetches the files again rather than opening the deleted ones"
        );
    }
}
