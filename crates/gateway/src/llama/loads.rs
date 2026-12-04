//! Loading and unloading local models while the Gateway runs: the load
//! route (S-10.5), the unload route (S-10.8) and load progress (S-10.22).
//! Its routes are in [`routes`]; llama-server's router routes, which load
//! and unload the same way, in [`router`] (S-4.13).
//!
//! A load route call finds the model ([`crate::library`], S-9.11), waits
//! for a load of the same model already running (S-10.4), and answers at
//! once when the model is ready, unless `reload` asks for a fresh start or
//! the call's settings would start its model server otherwise (S-10.7,
//! S-11.3): then it is stopped as an unload without `force` does (refused
//! with 409 `model_busy` while it answers requests) and loaded again; a
//! load that then fails leaves it stopped (S-10.6). Otherwise, one
//! decision at a time across all models, it makes room (S-10.11, S-10.12,
//! [`room`]): [`plan`] works out which other models give way, the least
//! recently used one that is ready and answering nothing first, for
//! `[local] max_loaded_models` (0 is no limit) and `co_residency`, with the
//! call's `keep_loaded`; with none left to unload
//! the call is refused. The start-up profile's loads are not limited
//! (S-10.32): they make no room.
//! Then the model's files are downloaded if needed (S-18) and its model
//! server started, on a thread of its own ([`super::load`]); a call whose
//! caller goes away leaves its load running, and the page follows it with
//! the load progress (OVERNIGHT-DECISIONS.md).
//!
//! An unload stops a ready model's server, or cancels its load (S-10.9),
//! refused while it answers requests unless `force` is given (S-10.10).
//! An unload through the routes deletes the kept saved conversations
//! (S-10.20, [`saves`]); idle unload is in [`idle`]. While llama.cpp is updated or switched,
//! new loads are refused ([`gate`], S-13.27). A `chat_template` that
//! cannot be used refuses a load first of all (S-11.21).

mod body;
#[cfg(test)]
mod fake_slots;
mod files;
pub(crate) mod gate;
mod helper;
mod hold;
mod idle;
mod named;
pub(crate) mod plan;
pub(crate) mod provisioning;
mod removed;
mod restart;
mod room;
mod router;
mod routes;
mod save_check;
pub(crate) mod saves;
mod settings;
mod validate;

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use axum::http::StatusCode;
use tokio::sync::{Mutex, watch};

use super::load::{Loader, Outcome};
use super::models::{LoadProgress, State, Unload};
use super::options::template_used;
use super::server::Server;
use super::template_check::at_load::allowed;
use crate::hf::Whose;
use crate::http::error::{ApiError, ErrorType};
use crate::library::Library;
use crate::library::target::{Named, Target};
use idle::starter;
use provisioning::NoProgram;
pub(crate) use saves::Saves;

/// Where downloads go and come from, and the Gateway's own Hugging Face
/// token (S-18.13).
pub(crate) struct Hub {
    /// The models folder.
    pub(crate) models_dir: PathBuf,
    /// `[hf] base_url`.
    pub(crate) base_url: String,
    /// The Gateway's own token, for the sign-in cookie only (S-3.8),
    /// swapped at apply (S-2.25).
    pub(crate) own_token: crate::hf::OwnToken,
    /// The Gateway's own folder of links to Ollama's files (S-19.12).
    pub(crate) ollama_links: PathBuf,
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
    /// The llama.cpp job: loads wait for no automatic install (S-13.41).
    job: super::manage::job::Job,
    /// One room decision at a time (S-10.11).
    room: Arc<Mutex<()>>,
    /// The `[local]` loading keys in effect (S-2.23).
    loading: std::sync::Mutex<crate::settings::Loading>,
    /// `[local] embedding_model` as written, fixed for the run (S-15.36).
    embedding_model: std::sync::Mutex<Option<String>>,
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
    /// Why it runs on the processor (S-13.40), or `None`.
    pub(crate) cpu_fallback: Option<&'static str>,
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

/// 503 `gateway_stopping`: no load begins once the stop sequence has
/// (S-1.24, S-8.7).
fn stopping() -> ApiError {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorType::Server,
        "gateway_stopping",
        "the Gateway is shutting down".to_owned(),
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
    /// and downloading through `hub`, refused during `job`'s automatic
    /// install (S-13.41).
    pub(crate) fn new(
        loader: Arc<Loader>,
        library: Arc<Library>,
        hub: Hub,
        job: super::manage::job::Job,
    ) -> Self {
        Self {
            loader,
            library,
            hub,
            program: watch::Sender::new(None),
            job,
            room: Arc::new(Mutex::new(())),
            loading: std::sync::Mutex::default(),
            embedding_model: std::sync::Mutex::default(),
        }
    }

    /// Loads of `models`, found in `library`, that start nothing, for unit
    /// tests.
    #[cfg(test)]
    pub(crate) fn for_tests(models: super::models::Models, library: Arc<Library>) -> Self {
        let loader = Loader {
            logs_dir: PathBuf::new(),
            secrets: crate::log::Secrets::default(),
            ports: super::port::Ports::default(),
            limits: std::sync::Mutex::new(super::server::Limits {
                stall: std::time::Duration::from_secs(1),
                max: std::time::Duration::from_secs(1),
            }),
            models,
            progress: crate::progress::Progress::new(),
            help: super::help::Cache::default(),
            slots_dir: PathBuf::new(),
            jobs: crate::downloads::Jobs::default(),
            record: super::children::Record::default(),
            fallback: super::fallback::Fallback::default(),
            home: PathBuf::new(),
            templates_dir: PathBuf::new(),
            hold: std::sync::Mutex::default(),
            saves: saves::Saves::default(),
        };
        let hub = Hub {
            models_dir: PathBuf::new(),
            base_url: String::new(),
            own_token: crate::hf::OwnToken::default(),
            ollama_links: PathBuf::new(),
        };
        Self::new(
            Arc::new(loader),
            library,
            hub,
            super::manage::job::Job::default(),
        )
    }

    /// A waiter's fresh load never begins in a stopping Gateway.
    fn not_stopping(&self) -> Result<(), ApiError> {
        if self.loader.models.is_stopping() {
            return Err(stopping());
        }
        Ok(())
    }

    /// Start-up has looked for the model server program: `program`, or why
    /// there is none.
    pub(crate) fn program_found(&self, program: Result<PathBuf, String>) {
        self.program.send_replace(Some(program));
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
            Ok(Named::QuantMissing(missing)) => Err(error(
                StatusCode::NOT_FOUND,
                ErrorType::InvalidRequest,
                "model_not_found",
                missing.message(),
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

    /// Loads the model `given` names (S-10.5) with the settings in effect
    /// (S-10.6); `reload` starts a ready one again (S-10.7); a download
    /// uses `whose` Hugging Face token (S-3.8, S-10.30, S-18.13). Calls
    /// `began` once this very call has begun the load (not when it waits
    /// on another caller's, S-1.19).
    pub(crate) async fn load_noting(
        self: &Arc<Self>,
        given: &str,
        (reload, whose): (bool, Whose),
        began: &(dyn Fn() + Sync),
    ) -> Result<Loaded, ApiError> {
        self.load_as(given, (reload, whose), (None, true), began)
            .await
    }

    /// [`Self::load_noting`] for the load route call numbered `call`, if
    /// any, with `keep_loaded` (S-10.12; a request that loads counts as
    /// keeping the others, S-10.2): the calls that began after it do not count (S-10.6), and a
    /// ready model the call's settings would start otherwise is started
    /// again (S-10.7).
    async fn load_as(
        self: &Arc<Self>,
        given: &str,
        (reload, whose): (bool, Whose),
        (call, keep_loaded): (Option<u64>, bool),
        began: &(dyn Fn() + Sync),
    ) -> Result<Loaded, ApiError> {
        let models = &self.loader.models;
        let Target { name, model, .. } = self.find(Some(given)).await?;
        // With what load route calls left behind (S-10.6).
        let model = models.in_effect_for(&name, model, call);
        // Before anything is stopped, unloaded or started, and before the
        // model's state changes (S-11.21).
        allowed(&model).await?;
        self.refused()?; // S-13.27
        super::load::notice_if_exited(models, &name); // S-1.17
        let program = match self.program().await {
            Ok(program) => program,
            Err(NoProgram::Installing) => return Err(provisioning::installing()),
            Err(NoProgram::Missing(reason)) => {
                let reason = format!("model \"{name}\": {reason}");
                self.loader.fail(&name, &reason);
                return Err(load_failed(reason));
            }
        };
        let mut changes = models.changes();
        let mut evicted = Vec::new();
        loop {
            let room = self.room.lock().await;
            // Checked under the lock an update or switch waits for before
            // it unloads every model (S-13.27).
            self.refused()?;
            // A call an unload ended stops here (the conductor's ruling).
            if call.is_some_and(|number| models.call_cancelled(&name, number)) {
                return Err(load_cancelled(&name));
            }
            let state = models.state(&name).map(|(state, _)| state);
            match state {
                // A load of this model is running: wait for it (S-10.4).
                Some(State::Loading | State::Downloading) => {
                    drop(room);
                    self.wait_for_load(&name, &mut changes).await;
                    continue;
                }
                // Left running unless the call would start it otherwise
                // (S-10.7, S-11.3).
                Some(State::Ready)
                    if !reload && (call.is_none() || !models.runs_otherwise(&name, &model)) =>
                {
                    return Ok(Loaded {
                        context: models.context(&name),
                        memory_warning: models.memory_warning(&name),
                        cpu_fallback: models
                            .cpu_fallback(&name)
                            .map(super::fallback::Reason::name),
                        name,
                        evicted,
                    });
                }
                // Started again, keeping a processor fallback (S-13.39).
                Some(State::Ready) => match models.unload_keeping_fallback(&name) {
                    Unload::Busy(count) => return Err(busy(&name, count)),
                    Unload::Stop(server) => stop(server).await,
                    Unload::Nothing | Unload::Cancel(_) => {}
                },
                _ => {}
            }
            // Its files are looked for under the lock, so a load that
            // waited behind a removal (S-19.24) fetches them again.
            // A load failing here forgets a kept fallback (S-13.39).
            let mut target =
                (self.find(Some(given)).await).inspect_err(|_| models.forget_fallback(&name))?;
            target.model = models.in_effect_for(&name, target.model, call);
            // An apply changed the template meanwhile: checked again.
            if template_used(&target.model) != template_used(&model) {
                allowed(&target.model).await?;
            }
            // A waiter's fresh load never begins in a stopping Gateway.
            self.not_stopping()?;
            // Checked and begun at once: the start-up profile may begin it
            // meanwhile (S-10.4). From here it reads `loading` (S-10.1).
            let Some(mine) = models.begin_for(&name, State::Loading, call, starter(call)) else {
                return Err(load_cancelled(&name)); // ended by an unload
            };
            if !mine {
                drop(room);
                self.wait_for_load(&name, &mut changes).await;
                continue;
            }
            began();
            // In S-10.5's order: room is made, then the files are looked
            // for (S-1.7).
            let made = self.make_room(&name, keep_loaded, &mut evicted).await;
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
            // A link's copy is checked against its pin, and fetched again
            // when it no longer matches (S-18.37).
            if target.needs_download() {
                models.downloading(&name);
            }
            drop(room);
            return match self.run(target, program, whose).await {
                Outcome::Ready => Ok(Loaded {
                    context: models.context(&name),
                    memory_warning: models.memory_warning(&name),
                    cpu_fallback: models
                        .cpu_fallback(&name)
                        .map(super::fallback::Reason::name),
                    name,
                    evicted,
                }),
                Outcome::Failed(reason) => Err(load_failed(reason)),
                Outcome::Cancelled => Err(load_cancelled(&name)),
                Outcome::TokenRejected => Err(files::token_rejected()),
                Outcome::Stopping => Err(load_failed(format!(
                    "model \"{name}\": the Gateway is stopping"
                ))),
            };
        }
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
        let stopped = self.unload_known(&name, force).await?;
        // Whether or not it was running, and whichever model the kept save
        // belongs to (S-10.20).
        self.loader.saves.delete();
        Ok((name, stopped))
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
            Some(given) => self.known(given).await?,
            None => self.find(None).await?.name,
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
