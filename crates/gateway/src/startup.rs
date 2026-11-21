//! Start-up, serving and the clean stop.
//!
//! The order (S-1.1, with the owner's sprint-1 answer): the test safeguard
//! in test builds; the command line, where `--version` and `--help` answer
//! before any file is touched; the run folder and the instance lock (C-3.3);
//! the log, rotated only by the lock holder (C-12.5); the settings, written
//! on first run; the profile (C-12.2, S-1.2); the listener; the discovery
//! file (C-1.2). A failure before
//! the discovery file is written goes to the log with its causes, and the
//! process exits with a non-zero status. Once the discovery file is
//! written, the Settings URL is printed or opened as the command line asks
//! ([`hand_off`], C-3.6; S-1.1 step 5). A launch that finds the lock held waits for the
//! holder instead of serving, then hands over its Settings page
//! ([`second`], C-3.5).
//!
//! Once serving, a background thread does the llama.cpp start-up work
//! (S-1.1 steps 6 and 7, [`crate::llama`]): it repairs an interrupted
//! install, looks for the model server program and, when none is found,
//! installs llama.cpp. Then, on the same thread, the profile's Hugging Face
//! models are downloaded and their model servers started (S-1.1 step 8,
//! [`crate::download`], [`crate::llama::load`]).
//!
//! Ctrl+C and `POST /shutdown` run the same stop sequence (S-1.24, [`stop`]):
//! `shutting down` is logged, event streams end, no new connections are
//! accepted, open ones get up to 10 seconds,
//! every model server is stopped (S-1.20), the discovery file is removed
//! if it is still this process's (C-1.3), and the process exits with 0.

pub(crate) mod cli;
pub(crate) mod config_file;
mod connections;
pub(crate) mod hand_off;
pub(crate) mod places;
#[cfg(debug_assertions)]
pub(crate) mod safeguard;
pub(crate) mod second;
pub(crate) mod stop;

use std::error::Error;
use std::fs::{self, File};
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::discovery::{self, DiscoveryError, InstanceLock, Published};
use crate::download;
use crate::http;
use crate::llama;
use crate::log::{Secrets, Sink};
use crate::progress::Progress;
use crate::settings::{self, SettingsError};
use cli::Launch;
use places::Places;
use stop::Stop;

/// How long open connections get to finish after the stop begins (S-1.24).
const STOP_GRACE: Duration = Duration::from_secs(10);

/// Why the Gateway could not start.
#[derive(Debug, thiserror::Error)]
pub(crate) enum StartError {
    /// The run folder could not be made.
    #[error("cannot make the run folder {}", path.display())]
    RunFolder {
        /// The folder.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The instance lock could not be opened or asked for.
    #[error("cannot take the instance lock {}", path.display())]
    Lock {
        /// The lock file.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The async runtime could not start.
    #[error("cannot start the async runtime")]
    Runtime(#[source] io::Error),
    /// The settings could not be had.
    #[error(transparent)]
    Settings(#[from] SettingsError),
    /// The listen address could not be bound.
    #[error("cannot listen on {address}")]
    Bind {
        /// The address from the settings.
        address: SocketAddr,
        /// Why.
        source: io::Error,
    },
    /// The bound address could not be read.
    #[error("cannot read the address the Gateway listens on")]
    LocalAddress(#[source] io::Error),
    /// The discovery file could not be written.
    #[error(transparent)]
    Discovery(#[from] DiscoveryError),
    /// The route table could not be built (R-25): two routes one request
    /// could reach, or a pattern that is not valid.
    #[error(transparent)]
    Routes(#[from] http::registry::TableError),
    /// The sign-in secret could not be chosen (S-3.3).
    #[error("cannot choose the sign-in secret: {0}")]
    Session(String),
    /// The secret location codes are made with could not be chosen
    /// (S-3.11).
    #[error("cannot choose the location-code secret: {0}")]
    Codes(String),
    /// The chat relay could not be made.
    #[error("cannot make the chat relay: {0}")]
    Relay(String),
    /// The HTTP client for Hugging Face could not be made.
    #[error("cannot set up the Hugging Face client: {0}")]
    Hf(String),
    /// `--profile` or `RUNVIL_PROFILE` names a profile the settings do not
    /// define (S-1.2).
    #[error("{0}")]
    Profile(String),
    /// Test builds: a folder the settings place is outside the temporary
    /// folder (R-41).
    #[cfg(debug_assertions)]
    #[error("{0}")]
    Safeguard(String),
    /// The server stopped without being asked to.
    #[error("the server stopped by itself: {0}")]
    ServerEnded(String),
}

/// `error` and each of its causes, joined by `: `.
pub(crate) fn causes(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

/// What taking the run folder and the instance lock found, with the log
/// opened to suit.
#[derive(Debug)]
pub(crate) struct Claim {
    /// The lock, held or held elsewhere, or why it could not be asked for.
    pub(crate) lock: Result<InstanceLock, StartError>,
    /// The log.
    pub(crate) sink: Sink,
    /// Problems met opening the log, to be logged once logging is on.
    pub(crate) notes: Vec<String>,
}

/// Makes the run folder and takes the instance lock, then opens the log:
/// rotated when this launch holds the lock, added to otherwise.
pub(crate) fn claim(places: &Places) -> Claim {
    let lock = fs::create_dir_all(&places.run_dir)
        .map_err(|source| StartError::RunFolder {
            path: places.run_dir.clone(),
            source,
        })
        .and_then(|()| {
            discovery::take_instance_lock(&places.instance_lock).map_err(|source| {
                StartError::Lock {
                    path: places.instance_lock.clone(),
                    source,
                }
            })
        });
    let rotate = matches!(lock, Ok(InstanceLock::Held(_)));
    let (sink, notes) = Sink::open(places, rotate);
    Claim { lock, sink, notes }
}

/// The library of the settings' models and the downloads in the models
/// folder (S-9.7), with the states in `models`.
fn library(
    places: &Places,
    settings: &settings::Settings,
    models: &llama::models::Models,
) -> Result<Arc<crate::library::Library>, StartError> {
    crate::library::Library::new(
        places.models_dir.clone(),
        settings.local_models.clone(),
        models.clone(),
    )
    .map(Arc::new)
    .map_err(StartError::Codes)
}

/// Serves until stopped, holding `lock` until the end. Logging must be on.
pub(crate) fn serve(
    places: &Places,
    lock: File,
    secrets: &Secrets,
    (launch, profile): (Launch, Option<String>),
) -> ExitCode {
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(StartError::Runtime)
        .and_then(|runtime| runtime.block_on(serving(places, secrets, launch, profile.as_deref())));
    let code = match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("runvil-gateway failed: {}", causes(&error));
            ExitCode::FAILURE
        }
    };
    drop(lock);
    code
}

/// Reads the settings, binds, publishes the discovery file and serves until
/// the stop is asked for (Ctrl+C or `POST /shutdown`), then runs the stop
/// sequence (S-1.24).
async fn serving(
    places: &Places,
    secrets: &Secrets,
    launch: Launch,
    profile: Option<&str>,
) -> Result<(), StartError> {
    let pid = std::process::id();
    let (settings, places) = &config_file::read_settings(places, secrets, pid)?;
    // S-1.1 step 4: the profile is chosen (C-12.2).
    let (profiles, start_up_models) = config_file::selection(settings, places, profile, pid)?;
    let listener = TcpListener::bind(settings.bind)
        .await
        .map_err(|source| StartError::Bind {
            address: settings.bind,
            source,
        })?;
    let address = listener.local_addr().map_err(StartError::LocalAddress)?;
    let published = Published::new(
        address.port(),
        settings.api_key.as_str(),
        pid,
        SystemTime::now(),
    )?;
    let stop = Stop::new();
    let progress = Progress::new();
    let (models, system, library, loader, loads, token, downloads) =
        services(places, settings, secrets, &progress, &start_up_models)?;
    let app = http::router(http::Gate {
        port: address.port(),
        key: settings.api_key.clone(),
        session: crate::auth::Session::new().map_err(StartError::Session)?,
        check_host: address.ip().is_loopback(),
        progress: progress.clone(),
        models: models.clone(),
        stop: stop.clone(),
        chat: crate::chat::Relay::new(crate::chat::Limits::from_seconds(
            settings.keepalive_seconds,
            settings.first_token_seconds,
            settings.stream_stall_seconds,
        ))
        .map_err(StartError::Relay)?,
        system: Arc::clone(&system),
        library,
        hf: hf_area(places, settings, token.clone())?,
        request_limit: settings.request_limit,
        loads: Arc::clone(&loads),
        downloads: Arc::clone(&downloads),
        profiles: Arc::clone(&profiles),
    })?;
    let (close, closing) = oneshot::channel::<()>();
    let signal = async move {
        let _ = closing.await;
    };
    let mut server = tokio::spawn(connections::serve(listener, app, signal));
    discovery::publish(places, &published)?;
    tracing::info!(
        "runvil-gateway {} serving on http://{address}",
        env!("CARGO_PKG_VERSION")
    );
    // S-1.1 step 5: the Settings URL printed or opened, as asked, off the
    // runtime's one thread on a thread left to run by itself, so opening a
    // browser never holds up serving or the stop.
    let (port, key, hand_places) = (
        address.port(),
        settings.api_key.as_str().to_owned(),
        places.clone(),
    );
    drop(std::thread::spawn(move || {
        hand_off::hand_off(launch, hand_off::When::Serving, port, &key, &hand_places);
    }));
    start_up(
        places,
        settings,
        secrets,
        (loader, loads, token),
        system,
        start_up_models,
    );
    let outcome = tokio::select! {
        ended = &mut server => Err(StartError::ServerEnded(format!("{ended:?}"))),
        () = stop.requested() => Ok(()),
        () = ctrl_c() => Ok(()),
    };
    if outcome.is_ok() {
        tracing::info!("shutting down");
        // Ends the event streams, which never end by themselves (C-7.4).
        stop.request();
        // No new download starts meanwhile.
        downloads.refuse_new();
        // No new connections; open ones may finish.
        let _ = close.send(());
        if tokio::time::timeout(STOP_GRACE, &mut server).await.is_err() {
            tracing::warn!(
                "open connections did not finish within {} seconds; dropping them",
                STOP_GRACE.as_secs()
            );
            server.abort();
        }
        // Then running downloads are cancelled and write their marks
        // (S-1.24, S-1.25).
        downloads.stop_all().await;
        // Every model server, ones still loading included (S-1.20).
        models.stop_all();
    }
    if let Err(error) = discovery::withdraw(places, pid) {
        tracing::warn!("{}", causes(&error));
    }
    if outcome.is_ok() {
        tracing::info!("stopped");
    }
    outcome
}

/// The services the routes and start-up share, as [`serving`] uses them.
type Services = (
    llama::models::Models,
    Arc<crate::system::System>,
    Arc<crate::library::Library>,
    Arc<llama::load::Loader>,
    Arc<llama::loads::Loads>,
    Option<String>,
    Arc<crate::downloads::Downloads>,
);

/// The models' states, the computer, the library, what starts the model
/// servers, the loads, the Gateway's own Hugging Face token and the
/// download manager.
fn services(
    places: &Places,
    settings: &settings::Settings,
    secrets: &Secrets,
    progress: &Progress,
    start_up_models: &[String],
) -> Result<Services, StartError> {
    let created = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let local_models = settings.local_models.iter().map(|model| model.name.clone());
    let models = llama::models::Models::new(local_models, created);
    let system = Arc::new(crate::system::System::new(crate::system::folders(places)));
    // Before serving, so a request never finds a start-up model not waiting.
    models.waiting_for_start_up(start_up_models);
    let library = library(places, settings, &models)?;
    let jobs = crate::downloads::Jobs::default();
    let loader = loader(places, settings, progress, (&models, &jobs));
    let token = hf_token(settings.hf_token.as_deref(), secrets);
    let downloads = Arc::new(crate::downloads::Downloads::new(
        jobs,
        crate::downloads::run::Work {
            models_dir: places.models_dir.clone(),
            base_url: settings.hf_base_url.clone(),
            token: None,
            mmproj: None,
            local_models: Arc::new(settings.local_models.clone()),
        },
        models.clone(),
        Arc::clone(&library),
    ));
    let loads = Arc::new(llama::loads::Loads::new(
        Arc::clone(&loader),
        Arc::clone(&library),
        llama::loads::Hub {
            models_dir: places.models_dir.clone(),
            base_url: settings.hf_base_url.clone(),
            own_token: token.clone(),
        },
    ));
    Ok((models, system, library, loader, loads, token, downloads))
}

/// What starts the model servers, holding the models' states and the
/// progress summary.
fn loader(
    places: &Places,
    settings: &settings::Settings,
    progress: &Progress,
    (models, jobs): (&llama::models::Models, &crate::downloads::Jobs),
) -> Arc<llama::load::Loader> {
    Arc::new(llama::load::Loader {
        logs_dir: places.logs_dir.clone(),
        ports: llama::port::Ports::default(),
        limits: llama::server::Limits {
            stall: Duration::from_secs(settings.load_stall_seconds),
            max: Duration::from_secs(settings.load_max_seconds),
        },
        models: models.clone(),
        progress: progress.clone(),
        help: llama::help::Cache::default(),
        slots_dir: places.runtime_dir.join("llama-slots"),
        jobs: jobs.clone(),
    })
}

/// Starts the background start-up work (S-1.1 steps 6 to 8): the
/// llama.cpp side, then the profile's models. The loads learn the model
/// server program first.
fn start_up(
    places: &Places,
    settings: &settings::Settings,
    secrets: &Secrets,
    (loader, loads, token): (
        Arc<llama::load::Loader>,
        Arc<llama::loads::Loads>,
        Option<String>,
    ),
    system: Arc<crate::system::System>,
    start_up_models: Vec<String>,
) {
    let environment = llama::Environment::from_env(|name| std::env::var_os(name));
    if let Some(token) = &environment.token {
        secrets.hide(token);
    }
    let progress = loader.progress.clone();
    let start_up = download::StartUp {
        models_dir: places.models_dir.clone(),
        hf_base_url: settings.hf_base_url.clone(),
        token,
        local_models: settings.local_models.clone(),
        profile_models: start_up_models,
        loader,
        loads: Arc::clone(&loads),
    };
    llama::start_up(
        places,
        settings.llama_server_path.clone(),
        environment,
        progress,
        Box::new(move |program| {
            system.use_program(program.as_ref().ok().cloned());
            loads.program_found(program.clone());
            download::start_up_models(&start_up, &program);
        }),
    );
}

/// Hugging Face through the Gateway (`/admin/hf/*`, S-17), with the
/// Gateway's own token for the sign-in cookie.
fn hf_area(
    places: &Places,
    settings: &settings::Settings,
    token: Option<String>,
) -> Result<Arc<crate::hf::Hf>, StartError> {
    crate::hf::Hf::new(
        settings.hf_base_url.clone(),
        token,
        places.models_dir.clone(),
    )
    .map(Arc::new)
    .map_err(StartError::Hf)
}

/// The Gateway's own Hugging Face token (S-2.2, S-18.13): `[hf] token`
/// from the settings file, else `HF_TOKEN` when set and not blank. It is
/// hidden from the log.
fn hf_token(setting: Option<&str>, secrets: &Secrets) -> Option<String> {
    let token = setting
        .map(str::to_owned)
        .or_else(|| std::env::var("HF_TOKEN").ok())
        .map(|token| token.trim().to_owned())
        .filter(|token| !token.is_empty())?;
    secrets.hide(&token);
    Some(token)
}

/// Waits for Ctrl+C; never ends when it cannot be listened for.
async fn ctrl_c() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::warn!("cannot listen for Ctrl+C: {error}");
        std::future::pending::<()>().await;
    }
}
