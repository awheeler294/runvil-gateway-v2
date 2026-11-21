//! Loading and unloading local models while the Gateway runs: the load
//! route (S-10.5), the unload route (S-10.8) and load progress (S-10.22).
//! Its routes are in [`routes`].
//!
//! A load route call finds the model ([`crate::library`], S-9.11), waits
//! for a load of the same model already running (S-10.4), and answers at
//! once when the model is ready (unless `reload` asks for a fresh start,
//! S-10.7). Otherwise, one decision at a time across all models, it makes
//! room (S-10.11): while a model other than this one occupies room, the
//! least recently used one that is ready and answering nothing is unloaded,
//! and with none left the call is refused. `[local] max_loaded_models` is
//! not read yet: its default, 1, applies, so loading a model replaces the
//! one before. The start-up profile's loads are not limited (S-10.32).
//! Then the model's files are downloaded if needed (S-18) and its model
//! server started, on a thread of its own ([`super::load`]); a call whose
//! caller goes away leaves its load running, and the page follows it with
//! the load progress (OVERNIGHT-DECISIONS.md).
//!
//! An unload stops a ready model's server, or cancels its load (S-10.9),
//! refused while it answers requests unless `force` is given (S-10.10).
//! The kept saved conversations an unload deletes (S-10.20) do not exist
//! yet: idle unload is not built.

mod hold;
mod routes;

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use axum::http::StatusCode;
use tokio::sync::{Mutex, oneshot, watch};

use super::load::{Loader, Outcome};
use super::models::{LoadProgress, State, Unload};
use super::server::{CANCELLED, Server};
use crate::download::{self, Place};
use crate::http::error::{ApiError, ErrorType};
use crate::library::Library;
use crate::library::hide::public_name;
use crate::library::target::{Named, Source, Target};

/// `[local] max_loaded_models`: its default (S-10.11).
pub(crate) const MAX_LOADED_MODELS: usize = 1;

/// Where downloads go and come from, and the Gateway's own Hugging Face
/// token (S-18.13).
pub(crate) struct Hub {
    /// The models folder.
    pub(crate) models_dir: PathBuf,
    /// `[hf] base_url`.
    pub(crate) base_url: String,
    /// The Gateway's own token, for the sign-in cookie only (S-3.8).
    pub(crate) own_token: Option<String>,
}

impl fmt::Debug for Hub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hub")
            .field("models_dir", &self.models_dir)
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

/// The loads and unloads; one per Gateway.
#[derive(Debug)]
pub(crate) struct Loads {
    loader: Arc<Loader>,
    library: Arc<Library>,
    hub: Hub,
    /// The model server program, or why there is none, once start-up has
    /// looked (S-1.4).
    program: watch::Sender<Option<Result<PathBuf, String>>>,
    /// One room decision at a time (S-10.11).
    room: Mutex<()>,
}

/// A load route's answer (S-10.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Loaded {
    /// The model's name.
    pub(crate) name: String,
    /// The models unloaded to make room, by their public names.
    pub(crate) evicted: Vec<String>,
    /// The context its model server runs with (S-10.25).
    pub(crate) context: Option<u32>,
    /// Its load report's warning (S-12.37), or `None`.
    pub(crate) memory_warning: Option<String>,
}

/// An error with `status`, `kind`, `code` and `message`.
fn error(status: StatusCode, kind: ErrorType, code: &'static str, message: String) -> ApiError {
    ApiError::new(status, kind, code, message)
}

/// 409 `model_busy` for `name` answering `count` requests (S-10.8).
fn busy(name: &str, count: usize) -> ApiError {
    error(
        StatusCode::CONFLICT,
        ErrorType::InvalidRequest,
        "model_busy",
        format!("`{name}` is answering {count} request(s); wait, or unload with force"),
    )
}

/// 502 `model_load_failed` with `reason` (S-10.28).
fn load_failed(reason: String) -> ApiError {
    error(
        StatusCode::BAD_GATEWAY,
        ErrorType::Server,
        "model_load_failed",
        reason,
    )
}

/// 503 `load_cancelled` for `name` (S-10.9).
fn load_cancelled(name: &str) -> ApiError {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorType::Server,
        "load_cancelled",
        format!("model \"{name}\": loading was cancelled"),
    )
}

/// Stops `server` off the async threads (S-1.20).
async fn stop(server: Arc<Server>) {
    let stopped = tokio::task::spawn_blocking(move || server.stop()).await;
    if let Err(error) = stopped {
        tracing::warn!("stopping a model server failed: {error}");
    }
}

impl Loads {
    /// The loads, starting models with `loader`, finding them in `library`
    /// and downloading through `hub`.
    pub(crate) fn new(loader: Arc<Loader>, library: Arc<Library>, hub: Hub) -> Self {
        Self {
            loader,
            library,
            hub,
            program: watch::Sender::new(None),
            room: Mutex::new(()),
        }
    }

    /// Loads of `models`, found in `library`, that start nothing, for unit
    /// tests.
    #[cfg(test)]
    pub(crate) fn for_tests(models: super::models::Models, library: Arc<Library>) -> Self {
        let loader = Loader {
            logs_dir: PathBuf::new(),
            ports: super::port::Ports::default(),
            limits: super::server::Limits {
                stall: std::time::Duration::from_secs(1),
                max: std::time::Duration::from_secs(1),
            },
            models,
            progress: crate::progress::Progress::new(),
            help: super::help::Cache::default(),
            slots_dir: PathBuf::new(),
            jobs: crate::downloads::Jobs::default(),
        };
        let hub = Hub {
            models_dir: PathBuf::new(),
            base_url: String::new(),
            own_token: None,
        };
        Self::new(Arc::new(loader), library, hub)
    }

    /// Start-up has looked for the model server program: `program`, or why
    /// there is none.
    pub(crate) fn program_found(&self, program: Result<PathBuf, String>) {
        self.program.send_replace(Some(program));
    }

    /// The model server program, once start-up has looked for it.
    async fn program(&self) -> Result<PathBuf, String> {
        let mut found = self.program.subscribe();
        let program = found.wait_for(Option::is_some).await;
        match program.as_deref() {
            Ok(Some(program)) => program.clone(),
            _ => Err("the Gateway is stopping".to_owned()),
        }
    }

    /// The model `given` names on the load routes, or with no name the
    /// only one known.
    async fn find(&self, given: Option<&str>) -> Result<Target, ApiError> {
        match Arc::clone(&self.library).target(given).await {
            Ok(Named::Model(target)) => Ok(*target),
            Ok(Named::NotFound) => Err(error(
                StatusCode::NOT_FOUND,
                ErrorType::InvalidRequest,
                "model_not_found",
                format!("The model `{}` does not exist.", given.unwrap_or_default()),
            )),
            Ok(Named::NotOne) => Err(ApiError::malformed(
                "`model` is required when more than one model is configured",
            )),
            Err(reason) => {
                let message = format!("finding the model failed: {reason}");
                tracing::error!("{message}");
                Err(error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorType::Server,
                    "blocking_task_failed",
                    message,
                ))
            }
        }
    }

    /// `name` as a caller is shown it (S-3.9).
    pub(crate) fn shown(&self, name: &str, paths: bool) -> String {
        self.library.shown(name, paths)
    }

    /// Loads the model `given` names (S-10.5); `reload` starts a ready one
    /// again (S-10.7); `own_token` lets a download use the Gateway's own
    /// Hugging Face token (the sign-in cookie, S-3.8).
    pub(crate) async fn load(
        self: &Arc<Self>,
        given: &str,
        reload: bool,
        own_token: bool,
    ) -> Result<Loaded, ApiError> {
        let name = self.find(Some(given)).await?.name;
        let models = &self.loader.models;
        let program = match self.program().await {
            Ok(program) => program,
            Err(reason) => {
                let reason = format!("model \"{name}\": {reason}");
                self.loader.fail(&name, &reason);
                return Err(load_failed(reason));
            }
        };
        let mut changes = models.changes();
        let mut evicted = Vec::new();
        loop {
            let room = self.room.lock().await;
            let state = models.state(&name).map(|(state, _)| state);
            match state {
                // A load of this model is running: wait for it (S-10.4).
                Some(State::Loading | State::Downloading) => {
                    drop(room);
                    self.wait_for_load(&name, &mut changes).await;
                    continue;
                }
                Some(State::Ready) if !reload => {
                    return Ok(Loaded {
                        context: models.context(&name),
                        memory_warning: models.memory_warning(&name),
                        name,
                        evicted,
                    });
                }
                Some(State::Ready) => match models.unload(&name, false) {
                    Unload::Busy(count) => return Err(busy(&name, count)),
                    Unload::Stop(server) => stop(server).await,
                    Unload::Nothing | Unload::Cancel(_) => {}
                },
                _ => {}
            }
            // Its files are looked for under the lock, so a load that
            // waited behind a removal (S-19.24) fetches them again.
            let target = self.find(Some(given)).await?;
            // Checked and begun at once: the start-up profile may begin it
            // meanwhile (S-10.4). From here it reads `loading` (S-10.1).
            if !models.try_begin(&name, State::Loading) {
                drop(room);
                self.wait_for_load(&name, &mut changes).await;
                continue;
            }
            // In S-10.5's order: room is made, then the files are looked
            // for (S-1.7).
            let made = self.make_room(&name, &mut evicted).await;
            if models.is_cancelled(&name) {
                models.cancelled(&name, false);
                return Err(load_cancelled(&name));
            }
            if let Err(refused) = made {
                // Back to `unloaded` (S-10.11).
                models.cancelled(&name, false);
                return Err(refused);
            }
            self.check_files(&target)?;
            if target.file.is_none() {
                models.downloading(&name);
            }
            drop(room);
            return match self.run(target, program, own_token).await {
                Outcome::Ready => Ok(Loaded {
                    context: models.context(&name),
                    memory_warning: models.memory_warning(&name),
                    name,
                    evicted,
                }),
                Outcome::Failed(reason) => Err(load_failed(reason)),
                Outcome::Cancelled => Err(load_cancelled(&name)),
                Outcome::Stopping => Err(load_failed(format!(
                    "model \"{name}\": the Gateway is stopping"
                ))),
            };
        }
    }

    /// Unloads other models until `name` has room (S-10.11), adding their
    /// public names to `evicted`; or the refusal when none can go.
    async fn make_room(&self, name: &str, evicted: &mut Vec<String>) -> Result<(), ApiError> {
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

    /// The refusal of a load whose files cannot be had: a file on this
    /// computer that is missing (S-1.7, `failed`), or a link (S-18.37, not
    /// built).
    fn check_files(&self, target: &Target) -> Result<(), ApiError> {
        let name = &target.name;
        match (&target.source, &target.file) {
            (Source::File, None) => {
                let reason = format!("model \"{name}\": file not found: {}", target.model.source);
                self.loader.fail(name, &reason);
                Err(error(
                    StatusCode::BAD_REQUEST,
                    ErrorType::InvalidRequest,
                    "model_file_missing",
                    reason,
                ))
            }
            (Source::Link, None) => {
                let reason =
                    format!("model \"{name}\": a model given by a link cannot be loaded yet");
                self.loader.fail(name, &reason);
                Err(load_failed(reason))
            }
            _ => Ok(()),
        }
    }

    /// Runs the load of `target` with `program` on a thread of its own,
    /// downloading its files first when they are missing; how it ended.
    async fn run(self: &Arc<Self>, target: Target, program: PathBuf, own_token: bool) -> Outcome {
        let (done, ended) = oneshot::channel();
        let loads = Arc::clone(self);
        let name = target.name.clone();
        let started = std::thread::Builder::new()
            .name("load".to_owned())
            .spawn(move || {
                let outcome = loads.blocking_load(&target, &program, own_token);
                let _ = done.send(outcome);
            });
        if let Err(error) = started {
            let reason = format!("model \"{name}\": cannot start its load ({error})");
            self.loader.fail(&name, &reason);
            return Outcome::Failed(reason);
        }
        ended
            .await
            .unwrap_or_else(|_| Outcome::Failed(format!("model \"{name}\": its load ended")))
    }

    /// [`Loads::run`]'s work, on its thread.
    fn blocking_load(
        &self,
        target: &Target,
        program: &std::path::Path,
        own_token: bool,
    ) -> Outcome {
        // A version the download manager writes (S-18.21).
        if let Source::Hub(source) = &target.source
            && let Some(reason) = self.loader.jobs.refuses_load(&self.hub.models_dir, source)
        {
            let reason = format!("model \"{}\": {reason}", target.name);
            self.loader.fail(&target.name, &reason);
            return Outcome::Failed(reason);
        }
        let file = match (&target.file, &target.source) {
            (Some(file), _) => file.clone(),
            (None, Source::Hub(source)) => {
                let place = Place {
                    models_dir: &self.hub.models_dir,
                    hf_base_url: &self.hub.base_url,
                    token: self.hub.own_token.as_deref().filter(|_| own_token),
                };
                match download::for_load(&place, &self.loader, &target.name, source) {
                    Ok(file) => file,
                    Err(reason) if reason == CANCELLED => return Outcome::Cancelled,
                    Err(reason) => {
                        return Outcome::Failed(format!("model \"{}\": {reason}", target.name));
                    }
                }
            }
            // Refused before the load began (`check_files`).
            (None, _) => {
                return Outcome::Failed(format!("model \"{}\": no file", target.name));
            }
        };
        self.loader.load(
            program,
            &target.model,
            &file,
            (target.projector.as_deref(), target.own_limit),
        )
    }

    /// Unloads the model `given` names (S-10.8), cancelling its load
    /// (S-10.9); its name and whether a running model server was stopped,
    /// a half-started one included.
    pub(crate) async fn unload(
        &self,
        given: &str,
        force: bool,
    ) -> Result<(String, bool), ApiError> {
        let name = self.find(Some(given)).await?.name;
        let models = &self.loader.models;
        let mut changes = models.changes();
        let mut stopped = false;
        loop {
            match models.unload(&name, force) {
                Unload::Busy(count) => return Err(busy(&name, count)),
                Unload::Stop(server) => {
                    tracing::info!("unloading model \"{name}\"");
                    stop(server).await;
                    return Ok((name, true));
                }
                Unload::Cancel(server) => {
                    tracing::info!("cancelling the load of model \"{name}\"");
                    if let Some(server) = server {
                        stop(server).await;
                        stopped = true;
                    }
                    self.wait_for_load(&name, &mut changes).await;
                    stopped |= models.take_cancel_stopped(&name);
                }
                Unload::Nothing => return Ok((name, stopped)),
            }
        }
    }

    /// The load progress of the model `given` names, or with no name the
    /// only one known (S-10.22): its name and progress; a model never
    /// loaded has none. A name the states know is answered without reading
    /// the disk.
    pub(crate) async fn progress(
        &self,
        given: Option<&str>,
    ) -> Result<(String, Option<LoadProgress>), ApiError> {
        let models = &self.loader.models;
        let name = match given {
            Some(given) if models.state(given).is_some() => given.to_owned(),
            _ => self.find(given).await?.name,
        };
        let progress = models.progress(&name);
        Ok((name, progress))
    }

    /// Waits while `name` is `loading` or `downloading`, woken by
    /// `changes`.
    async fn wait_for_load(&self, name: &str, changes: &mut watch::Receiver<u64>) {
        loop {
            changes.borrow_and_update();
            let state = self.loader.models.state(name).map(|(state, _)| state);
            if !matches!(state, Some(State::Loading | State::Downloading)) {
                return;
            }
            if changes.changed().await.is_err() {
                return;
            }
        }
    }
}
