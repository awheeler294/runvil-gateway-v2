//! The processor fallback (S-13.35 to S-13.40): when the Gateway's own
//! automatic Vulkan build with automatic placement crashes hard while a
//! model server starts, the start is replayed once on the processor, from a
//! copy of the install without the graphics libraries ([`copy`]); the model
//! keeps running there until it is unloaded (S-13.39), and its load report
//! says `cpu_fallback` (S-13.40). Leftover copies are removed at start-up
//! ([`leftovers`], S-1.16).
//!
//! S-12.5's Vulkan reading is not built yet (feature 13), so its outcome
//! counts as "other" (OVERNIGHT-DECISIONS.md 166): no load is suspect, a
//! start on the card has S-13.36's limits for that outcome, a stall is
//! never replayed and no load starts on the processor at once
//! (`vulkan_startup_stall` and `vulkan_no_device` never happen yet). The
//! retries before a replay (S-15.25, S-12.43, S-12.38), projectors and
//! helper models on the processor, and the model's own placement settings
//! other than `gpu_layers` (S-11, S-12) come with those features: the rule
//! ([`when`]) takes them once they exist.

pub(crate) mod copy;
pub(crate) mod leftovers;
pub(crate) mod limits;
pub(crate) mod when;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use super::find::Source;
use super::models::Models;
use super::server::{self, Launch, Started};
use super::{load, record};

/// Where the program in use came from (S-13.22), shared with
/// [`super::manage::Manage`], which notes it at each look.
pub(crate) type SharedSource = Arc<Mutex<Option<Source>>>;

/// S-13.37's warning, logged before a replay (S-13.40).
pub(crate) const WARNING: &str = "The auto-selected Vulkan build hard-crashed (stopped making progress) during startup; retrying once with llama.cpp devices disabled";

/// S-13.39's failure when a kept fallback's copy cannot be made again.
pub(crate) const NOT_AGAIN: &str = "The earlier processor fallback could not be set up again; reinstall the Gateway's llama.cpp (runvil-gateway --install-llama-cpp) to repair it.";

/// S-13.37's reason when a start on the card showed no loading progress
/// for its window.
pub(crate) const NO_PROGRESS: &str = "no loading progress";

/// S-13.37's reason when a start on the card reached its total limit.
pub(crate) const STARTUP_LIMIT: &str = "startup time limit reached";

/// The message of a start ended by its time limits for `why`
/// ([`NO_PROGRESS`] or [`STARTUP_LIMIT`]): for a start `on_card` of a load
/// that may fall back, S-13.37's, else `generic` (S-1.11). `Last output:`
/// and the last lines follow.
pub(crate) fn limit_message(on_card: bool, name: &str, why: &str, generic: String) -> String {
    if !on_card {
        return generic;
    }
    format!(
        "model \"{name}\": llama-server did not finish starting on the auto-selected Vulkan build ({why}). If this keeps happening, switch llama.cpp to the processor-only build (from the Settings page, or runvil-gateway --install-llama-cpp --backend cpu) to run models without the Vulkan driver."
    )
}

/// Why a model runs on the processor (S-13.40).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reason {
    /// Its start on the card crashed hard.
    StartupCrash,
    /// Its start on the card stopped making progress after a suspect
    /// reading (needs S-12.5).
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "needs S-12.5's reading (feature 13)")
    )]
    StartupStall,
    /// The Vulkan reading found no device (needs S-12.5).
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "needs S-12.5's reading (feature 13)")
    )]
    NoDevice,
}

impl Reason {
    /// Its name in the load report (S-13.40).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::StartupCrash => "vulkan_startup_crash",
            Self::StartupStall => "vulkan_startup_stall",
            Self::NoDevice => "vulkan_no_device",
        }
    }
}

/// What the fallback needs; one per Gateway.
#[derive(Debug, Clone, Default)]
pub(crate) struct Fallback {
    /// `<home>/.runvil/runtime`, where the copies go (S-13.38).
    runtime_dir: PathBuf,
    /// The program's own llama.cpp folder, holding its record (S-13.2).
    install_dir: PathBuf,
    /// Where the program in use came from.
    source: SharedSource,
}

impl Fallback {
    /// Copies into `runtime_dir`, the own install in `install_dir`, the
    /// program's source as `source` says.
    pub(crate) fn new(runtime_dir: PathBuf, install_dir: PathBuf, source: SharedSource) -> Self {
        Self {
            runtime_dir,
            install_dir,
            source,
        }
    }

    /// Whether a load with the program `program` and `placement` may fall
    /// back (S-13.35): the program's own install (`own`), a Vulkan build
    /// (S-12.1) whose record counts as automatic (S-13.19, S-13.20), and
    /// automatic placement.
    pub(crate) fn may(&self, program: &Path, placement: &when::Placement<'_>) -> bool {
        let source = *self.source.lock().unwrap_or_else(PoisonError::into_inner);
        source == Some(Source::Own)
            && crate::system::cards::backend(program) == "vulkan"
            && record::read(&self.install_dir).is_some_and(|record| when::automatic(&record))
            && when::automatic_placement(placement)
    }

    /// Starts the model server of `launch` (S-1.7), on the processor
    /// straight away when the model kept a fallback (S-13.39), else on the
    /// card and, after a hard crash, replayed once on the processor
    /// (S-13.37, S-13.38). The model's kept fallback is set or forgotten.
    pub(crate) async fn start(
        &self,
        launch: &Launch<'_>,
        models: &Models,
    ) -> Result<Started, String> {
        let name = launch.name;
        let placement =
            when::Placement::of_load(launch.gpu_layers, launch.options, &when::gateway_env);
        if !self.may(launch.program, &placement) {
            models.forget_fallback(name);
            return server::start(launch, models).await;
        }
        if let Some(reason) = models.kept_fallback(name) {
            let Ok(copy) = copy::make(&self.runtime_dir, launch.program) else {
                models.forget_fallback(name);
                return Err(NOT_AGAIN.to_owned());
            };
            tracing::warn!(
                "model \"{name}\": starting on the processor again ({})",
                reason.name()
            );
            return on_processor(launch, copy, models, reason).await;
        }
        let exit = OnceLock::new();
        let card = Launch {
            limits: limits::for_card(
                limits::NOT_READ,
                true,
                launch.limits,
                load::bytes_total(launch.file, None),
            ),
            card: Some(&exit),
            ..launch.clone()
        };
        let failed = match server::start(&card, models).await {
            Ok(started) => return Ok(started),
            Err(failed) => failed,
        };
        let crashed = exit.get().copied().is_some_and(hard_crash);
        if !crashed || models.is_cancelled(name) || models.is_stopping() {
            return Err(failed);
        }
        tracing::warn!("model \"{name}\": {WARNING}");
        match copy::make(&self.runtime_dir, launch.program) {
            Ok(copy) => on_processor(launch, copy, models, Reason::StartupCrash).await,
            Err(why) => {
                tracing::warn!("model \"{name}\": no processor-only copy, so no replay ({why})");
                Err(failed)
            }
        }
    }
}

/// Starts `launch` on the processor from `copy` with S-1.11's limits;
/// on success the model keeps `reason` (S-13.39).
async fn on_processor(
    launch: &Launch<'_>,
    copy: copy::Copy,
    models: &Models,
    reason: Reason,
) -> Result<Started, String> {
    let copy = Arc::new(copy);
    let replay = Launch {
        program: copy.program(),
        copy: Some(Arc::clone(&copy)),
        card: None,
        ..launch.clone()
    };
    let started = server::start(&replay, models).await;
    match &started {
        Ok(_) => models.fell_back(launch.name, reason),
        Err(_) => models.forget_fallback(launch.name),
    }
    started
}

/// Whether `status` is a hard crash (S-13.37).
fn hard_crash(status: ExitStatus) -> bool {
    #[cfg(unix)]
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    let signal = None;
    when::hard_crash(status.code(), signal)
}

/// The options of a replay on the processor (S-13.38): `args` without
/// the placement options (`--fit`, the layer counts) when `on_processor`,
/// then `--gpu-layers 0 --fit off --device none`; else `args` as they are.
pub(crate) fn processor_options(on_processor: bool, args: Vec<OsString>) -> Vec<OsString> {
    const PLACEMENT: [&str; 4] = ["--fit", "-ngl", "--gpu-layers", "--n-gpu-layers"];
    if !on_processor {
        return args;
    }
    let mut kept = Vec::with_capacity(args.len() + 6);
    let mut words = args.into_iter();
    while let Some(word) = words.next() {
        if PLACEMENT.iter().any(|option| word == *option) {
            words.next();
            continue;
        }
        kept.push(word);
    }
    for word in ["--gpu-layers", "0", "--fit", "off", "--device", "none"] {
        kept.push(word.into());
    }
    kept
}

#[cfg(test)]
#[path = "fallback-tests.rs"]
mod tests;
