//! Automatic Vulkan-to-CPU crash fallback and
//! processor-only runtime copy management.

use crate::error::LlamaError;
use crate::find::{self as record, Record, Source};
use crate::options::LoadOptions;
use crate::output::Output;
use crate::server::{
    self, AttemptFailure, AttemptSettings, LaunchObserver, LaunchSpec, LimitKind, Limits,
    ProgressRule, Started,
};
pub(crate) use gateway_platform::{
    CPU_COPY_OWNER_FILE as OWNER_FILE, CPU_COPY_PREFIX as PREFIX, cpu_copy_owner as copy_owner,
    is_cpu_copy_name as is_copy_name,
};
use gateway_platform::{
    System, VulkanReading as Reading, ggml_backend, is_pid_running, random_hex_key, same_env_var,
};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Shared holder tracking where the active `llama-server` executable came from.
pub type SharedSource = Arc<Mutex<Option<Source>>>;

pub(crate) const WARNING: &str = "The auto-selected Vulkan build hard-crashed (stopped making progress) during startup; retrying once with llama.cpp devices disabled";
pub(crate) const NOT_AGAIN: &str = "The earlier processor fallback could not be set up again; reinstall the Gateway's llama.cpp (runvil-gateway --install-llama-cpp) to repair it.";
pub(crate) const NO_PROGRESS: &str = "no loading progress";
pub(crate) const STARTUP_LIMIT: &str = "startup time limit reached";

pub(crate) fn limit_message(on_card: bool, name: &str, why: &str, generic: String) -> String {
    if !on_card {
        return generic;
    }
    format!(
        "model \"{name}\": llama-server did not finish starting on the auto-selected Vulkan build ({why}). If this keeps happening, switch llama.cpp to the processor-only build (from the Settings page, or runvil-gateway --install-llama-cpp --backend cpu) to run models without the Vulkan driver."
    )
}

/// Reason a model is running on the CPU fallback copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Vulkan startup crashed with a fatal fault/signal.
    StartupCrash,
    /// Vulkan startup stalled after a suspect device probe.
    StartupStall,
    /// Vulkan probe reported no devices.
    NoDevice,
}

impl Reason {
    /// Wire identifier reported in model status (`vulkan_startup_crash`, etc.).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::StartupCrash => "vulkan_startup_crash",
            Self::StartupStall => "vulkan_startup_stall",
            Self::NoDevice => "vulkan_no_device",
        }
    }
}

/// Vulkan-to-CPU crash fallback coordinator; all fields are private.
#[derive(Debug, Clone)]
pub struct Fallback {
    runtime_dir: PathBuf,
    install_dir: PathBuf,
    source: SharedSource,
    system: Arc<System>,
}

impl Default for Fallback {
    fn default() -> Self {
        Self::new(
            PathBuf::new(),
            PathBuf::new(),
            Arc::new(Mutex::new(None)),
            Arc::new(System::new(Vec::new())),
        )
    }
}

/// One load's fallback state: its Vulkan probe reading is taken at most once,
/// only when the load may fall back, and reused by its retry steps (S-12.9).
#[derive(Debug)]
pub struct LoadFallback {
    fallback: Fallback,
    reading: OnceLock<Option<Reading>>,
    first: AtomicBool,
}

/// How a start through [`LoadFallback::start`] ended.
#[derive(Debug)]
pub enum FallbackStart {
    /// The model server is ready.
    Started(Started),
    /// The start failed before any processor-only path; out-of-memory retry
    /// steps may still apply (S-12.38).
    Failed(LlamaError),
    /// The start failed on the processor-only path (a replay or a no-device
    /// start): the load ends with this error without another round (S-13.37).
    Terminal(LlamaError),
}

/// Whether a Vulkan reading is suspect for the fallback limits (S-13.36).
pub(crate) const fn suspect(reading: Reading) -> bool {
    matches!(reading, Reading::Timeout | Reading::Crashed)
}

impl Fallback {
    /// Creates a [`Fallback`] coordinator writing CPU copies under `runtime_dir`
    /// and inspecting `<install_dir>/runvil-llama.json`.
    #[must_use]
    pub fn new(
        runtime_dir: PathBuf,
        install_dir: PathBuf,
        source: SharedSource,
        system: Arc<System>,
    ) -> Self {
        Self {
            runtime_dir,
            install_dir,
            source,
            system,
        }
    }

    /// Prepares the fallback state for one load.
    #[must_use]
    pub fn for_load(&self) -> LoadFallback {
        LoadFallback {
            fallback: self.clone(),
            reading: OnceLock::new(),
            first: AtomicBool::new(true),
        }
    }

    pub(crate) fn build_may_fall_back(&self, program: &Path) -> bool {
        let source = *self.source.lock().unwrap_or_else(PoisonError::into_inner);
        source == Some(Source::Own)
            && ggml_backend(program) == "vulkan"
            && record::read(&self.install_dir).is_some_and(|record| automatic(&record))
    }

    pub(crate) fn may(&self, program: &Path, placement: &Placement<'_>) -> bool {
        self.build_may_fall_back(program) && automatic_placement(placement)
    }
}

impl LoadFallback {
    /// Starts one attempt of this load, given whether the out-of-memory retries
    /// are exhausted: an out-of-memory hard crash is replayed only then, after
    /// all retries (S-12.38, S-13.37). A kept `StartupCrash` fallback whose
    /// build may still fall back and whose placement is automatic or
    /// `gpu_layers` 0 starts on the processor without reading the Vulkan
    /// probe (S-13.39); otherwise the load's Vulkan reading is taken once when
    /// this start's program and placement may fall back (S-12.9, S-13.35).
    pub async fn start(
        &self,
        launch: &LaunchSpec<'_>,
        observer: &dyn LaunchObserver,
        allow_oom_replay: bool,
    ) -> FallbackStart {
        let name = launch.name;
        let placement = Placement::of_load(launch.gpu_layers, launch.options, &gateway_env);
        if let Some(reason) = observer.kept_fallback(name) {
            if reason == Reason::StartupCrash
                && self.fallback.build_may_fall_back(launch.program)
                && kept_placement(&placement)
            {
                let Ok(copy) = make(&self.fallback.runtime_dir, launch.program) else {
                    observer.on_forget_fallback(name);
                    return FallbackStart::Terminal(LlamaError::Launch {
                        message: NOT_AGAIN.to_owned(),
                    });
                };
                tracing::warn!(
                    "model \"{name}\": starting on the processor again ({})",
                    reason.name()
                );
                return processor_started(on_processor(launch, copy, observer, reason).await);
            }
            // Other reasons, and a kept crash that no longer applies, are
            // decided again at each start (S-13.39).
            observer.on_forget_fallback(name);
        }
        if !self.fallback.may(launch.program, &placement) {
            observer.on_forget_fallback(name);
            return match server::start(launch, observer).await {
                Ok(started) => FallbackStart::Started(started),
                Err(error) => FallbackStart::Failed(error),
            };
        }
        let reading = self
            .reading
            .get_or_init(|| self.fallback.system.vulkan_reading(launch.program))
            .unwrap_or(Reading::Error);
        let first_on_card = self.first.swap(false, Ordering::Relaxed);
        if reading == Reading::NoDevice {
            let copy = match make(&self.fallback.runtime_dir, launch.program) {
                Ok(copy) => copy,
                Err(why) => {
                    tracing::warn!(
                        "model \"{name}\": Vulkan found no device, but no processor-only copy ({why})"
                    );
                    observer.on_forget_fallback(name);
                    return FallbackStart::Terminal(LlamaError::Launch { message: why });
                }
            };
            tracing::warn!(
                "model \"{name}\": Vulkan found no device; starting on the processor ({})",
                Reason::NoDevice.name()
            );
            return processor_started(on_processor(launch, copy, observer, Reason::NoDevice).await);
        }
        let suspect = suspect(reading);
        let model_file_bytes = server::model_bytes_total(launch.file, None);
        let settings = AttemptSettings {
            limits: for_card(reading, first_on_card, launch.limits, model_file_bytes),
            progress: if suspect {
                ProgressRule::MemoryOnly
            } else {
                ProgressRule::OutputOrMemory
            },
            copy: None,
        };
        let failure = match server::start_attempt(launch, observer, settings).await {
            Ok(started) => return FallbackStart::Started(started),
            Err(failure) => failure,
        };
        let CardFailure {
            error: failed,
            crashed,
            stalled,
        } = card_failure(failure, suspect, name);
        let out_of_memory = matches!(&failed, LlamaError::Exited { output, .. }
            if crate::fit::out_of_memory(output));
        let Some(reason) = replay_reason(crashed, stalled, out_of_memory, allow_oom_replay) else {
            return FallbackStart::Failed(failed);
        };
        if observer.is_cancelled(name) || observer.is_stopping() {
            return FallbackStart::Failed(failed);
        }
        tracing::warn!("model \"{name}\": {WARNING}");
        match make(&self.fallback.runtime_dir, launch.program) {
            Ok(copy) => processor_started(on_processor(launch, copy, observer, reason).await),
            Err(why) => {
                tracing::warn!("model \"{name}\": no processor-only copy, so no replay ({why})");
                FallbackStart::Failed(failed)
            }
        }
    }
}

/// What a failed card start tells the replay rule (S-13.37).
struct CardFailure {
    error: LlamaError,
    crashed: bool,
    stalled: bool,
}

/// Turns a failed card attempt into its error and replay facts.
fn card_failure(failure: AttemptFailure, suspect: bool, name: &str) -> CardFailure {
    match failure {
        AttemptFailure::Exited { error, status } => CardFailure {
            error,
            crashed: status_is_hard_crash(status),
            stalled: false,
        },
        AttemptFailure::Limit {
            kind,
            message,
            output,
        } => {
            let why = match kind {
                LimitKind::Stall => NO_PROGRESS,
                LimitKind::Total => STARTUP_LIMIT,
            };
            let message = limit_message(true, name, why, message);
            CardFailure {
                error: LlamaError::Launch {
                    message: Output::quoted_lines(&message, &output),
                },
                crashed: false,
                stalled: suspect && kind == LimitKind::Stall,
            }
        }
        AttemptFailure::Other(error) => CardFailure {
            error,
            crashed: false,
            stalled: false,
        },
    }
}

/// A processor-only start's failure is terminal (S-13.37).
fn processor_started(result: Result<Started, LlamaError>) -> FallbackStart {
    match result {
        Ok(started) => FallbackStart::Started(started),
        Err(error) => FallbackStart::Terminal(error),
    }
}

async fn on_processor(
    launch: &LaunchSpec<'_>,
    copy: Copy,
    observer: &dyn LaunchObserver,
    reason: Reason,
) -> Result<Started, LlamaError> {
    let copy = Arc::new(copy);
    let replay = LaunchSpec {
        program: copy.program(),
        ..launch.clone()
    };
    let settings = AttemptSettings {
        limits: launch.limits,
        progress: ProgressRule::OutputOrMemory,
        copy: Some(Arc::clone(&copy)),
    };
    let started = server::start_attempt(&replay, observer, settings)
        .await
        .map_err(AttemptFailure::into_error);
    match &started {
        Ok(_) => observer.on_fell_back(launch.name, reason),
        Err(_) => observer.on_forget_fallback(launch.name),
    }
    started
}

fn status_is_hard_crash(status: ExitStatus) -> bool {
    #[cfg(unix)]
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    let signal = None;
    hard_crash(status.code(), signal)
}

/// Whether a failed card start is replayed on the processor: a hard crash
/// always is, except an out-of-memory one while retry steps remain (S-12.38,
/// S-13.37); a stall after a suspect reading is (S-13.37).
pub(crate) const fn should_replay(
    crashed: bool,
    out_of_memory: bool,
    allow_oom_replay: bool,
) -> bool {
    crashed && (!out_of_memory || allow_oom_replay)
}

/// Which processor replay a failed card start gets, if any (S-13.37).
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "the hard crash, stall, out-of-memory and retry-exhausted conditions each come straight from S-13.37 and S-12.38"
)]
pub(crate) const fn replay_reason(
    crashed: bool,
    stalled: bool,
    out_of_memory: bool,
    allow_oom_replay: bool,
) -> Option<Reason> {
    if should_replay(crashed, out_of_memory, allow_oom_replay) {
        Some(Reason::StartupCrash)
    } else if !crashed && stalled {
        Some(Reason::StartupStall)
    } else {
        None
    }
}

pub(crate) const REMOVE_RETRY: Duration = Duration::from_secs(3);

const GRAPHICS: [&str; 9] = [
    "cann", "cuda", "hip", "metal", "musa", "opencl", "sycl", "virtgpu", "vulkan",
];

#[derive(Debug)]
pub(crate) struct Copy {
    folder: PathBuf,
    program: PathBuf,
    removed: AtomicBool,
}

impl Copy {
    pub(crate) fn program(&self) -> &Path {
        &self.program
    }

    pub(crate) fn remove(&self) {
        if self.removed.swap(true, Ordering::Relaxed) {
            return;
        }
        if let Err(error) = remove_folder(&self.folder, REMOVE_RETRY) {
            tracing::warn!(
                "cannot remove the processor-only copy {} ({error}); the next start removes it",
                self.folder.display()
            );
        }
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        self.remove();
    }
}

fn is_library(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension == "dll" || extension == "dylib")
        || name.contains(".so")
}

fn ggml_name(name: &str) -> &str {
    name.strip_prefix("lib")
        .filter(|rest| rest.starts_with("ggml-"))
        .unwrap_or(name)
}

fn is_graphics(name: &str) -> bool {
    ggml_name(name)
        .strip_prefix("ggml-")
        .is_some_and(|rest| GRAPHICS.iter().any(|library| rest.starts_with(library)))
}

fn is_processor(name: &str) -> bool {
    ggml_name(name).starts_with("ggml-cpu")
}

fn link(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to).or_else(|_| fs::copy(from, to).map(|_| ()))
}

fn reason(context: &str, path: &Path, error: &impl std::fmt::Display) -> String {
    format!("{context} {}: {error}", path.display())
}

fn new_folder(runtime_dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(runtime_dir).map_err(|error| reason("cannot make", runtime_dir, &error))?;
    let mut last = String::new();
    for _ in 0..5 {
        let key = random_hex_key().map_err(|error| error.to_string())?;
        let folder = runtime_dir.join(format!("{PREFIX}{}", key.get(..16).unwrap_or(&key)));
        match fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) => last = reason("cannot make", &folder, &error),
        }
    }
    Err(last)
}

pub(crate) fn make(runtime_dir: &Path, program: &Path) -> Result<Copy, String> {
    let (Some(source), Some(program_name)) = (program.parent(), program.file_name()) else {
        return Err(format!(
            "{} names no program in a folder",
            program.display()
        ));
    };
    let folder = new_folder(runtime_dir)?;
    let copy = Copy {
        program: folder.join(program_name),
        folder,
        removed: AtomicBool::new(false),
    };
    let owner = copy.folder.join(OWNER_FILE);
    gateway_platform::atomic_replace(&owner, std::process::id().to_string().as_bytes())
        .map_err(|error| reason("cannot write", &owner, &error))?;
    link(program, &copy.program).map_err(|error| reason("cannot link", program, &error))?;
    let entries = fs::read_dir(source).map_err(|error| reason("cannot read", source, &error))?;
    let mut processor = false;
    for entry in entries {
        let entry = entry.map_err(|error| reason("cannot read", source, &error))?;
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_lowercase();
        let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if !is_file || name == program_name || !is_library(&lower) || is_graphics(&lower) {
            continue;
        }
        processor |= is_processor(&lower);
        let from = entry.path();
        link(&from, &copy.folder.join(&name))
            .map_err(|error| reason("cannot link", &from, &error))?;
    }
    if !processor {
        return Err(format!(
            "{} holds no processor library (ggml-cpu)",
            source.display()
        ));
    }
    Ok(copy)
}

pub(crate) fn remove_folder(folder: &Path, retry: Duration) -> io::Result<()> {
    let deadline = Instant::now() + retry;
    loop {
        match remove_once(folder) {
            Ok(()) => return Ok(()),
            Err(error) if Instant::now() >= deadline => return Err(error),
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        const REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

fn remove_link(path: &Path) -> io::Result<()> {
    fs::remove_dir(path).or_else(|_| fs::remove_file(path))
}

fn remove_once(folder: &Path) -> io::Result<()> {
    match fs::symlink_metadata(folder) {
        Ok(meta) if is_link(&meta) => return remove_link(folder),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name() == OWNER_FILE {
            continue;
        }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if is_link(&meta) {
            remove_link(&path)?;
        } else if meta.is_dir() {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    match fs::remove_file(folder.join(OWNER_FILE)) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::remove_dir(folder)
}

/// Removes any leftover `llama-cpu-*` folders under `runtime_dir` whose owner
/// PID is no longer running.
pub fn remove(runtime_dir: &Path, after_stopping: bool) -> usize {
    remove_with(runtime_dir, after_stopping, is_pid_running)
}

fn remove_with(runtime_dir: &Path, after_stopping: bool, running: impl Fn(u32) -> bool) -> usize {
    let Ok(entries) = fs::read_dir(runtime_dir) else {
        return 0;
    };
    let retry = if after_stopping {
        REMOVE_RETRY
    } else {
        Duration::ZERO
    };
    let mut removed = 0;
    for entry in entries.filter_map(Result::ok) {
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if !is_folder || !is_copy_name(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let folder = entry.path();
        if copy_owner(&folder).is_none_or(&running) {
            continue;
        }
        match remove_folder(&folder, retry) {
            Ok(()) => removed += 1,
            Err(error) => tracing::warn!(
                "cannot remove the leftover processor-only copy {} ({error}); the next start tries again",
                folder.display()
            ),
        }
    }
    if removed > 0 {
        tracing::info!("removed {removed} leftover processor-only llama.cpp copy(ies)");
    }
    removed
}

#[cfg(test)]
pub(crate) const NOT_READ: Reading = Reading::Error;

const GIB: u128 = 1 << 30;

fn per_gib(seconds: u64, bytes: u64) -> Duration {
    let millis = u128::from(seconds) * 1000 * u128::from(bytes) / GIB;
    Duration::from_millis(u64::try_from(millis).unwrap_or(u64::MAX))
}

pub(crate) fn for_card(reading: Reading, first: bool, limits: Limits, model_bytes: u64) -> Limits {
    let (stall, total) = if suspect(reading) {
        let window = if first {
            limits.stall.min(Duration::from_secs(300))
        } else {
            limits.stall
        };
        (window, window.max(per_gib(60, model_bytes)))
    } else {
        let three = limits.stall.saturating_mul(3);
        (limits.stall, three.max(per_gib(180, model_bytes)))
    };
    Limits {
        stall,
        max: total.min(limits.max),
    }
}

const OPTIONS: [&str; 31] = [
    "-sm",
    "--split-mode",
    "-ts",
    "--tensor-split",
    "-ngl",
    "--gpu-layers",
    "--n-gpu-layers",
    "-fit",
    "--fit",
    "-ncmoe",
    "--n-cpu-moe",
    "-cmoe",
    "--cpu-moe",
    "--device",
    "-dev",
    "--main-gpu",
    "-mg",
    "-ot",
    "--override-tensor",
    "-otd",
    "--override-tensor-draft",
    "--spec-draft-override-tensor",
    "--spec-draft-device",
    "-devd",
    "--device-draft",
    "--spec-draft-ngl",
    "-ngld",
    "--gpu-layers-draft",
    "--n-gpu-layers-draft",
    "--mmproj-offload",
    "--no-mmproj-offload",
];

const VARIABLES: [&str; 14] = [
    "LLAMA_ARG_CPU_MOE",
    "LLAMA_ARG_N_CPU_MOE",
    "LLAMA_ARG_N_GPU_LAYERS",
    "LLAMA_ARG_TENSOR_SPLIT",
    "LLAMA_ARG_FIT",
    "LLAMA_ARG_FIT_TARGET",
    "LLAMA_ARG_FIT_CTX",
    "LLAMA_ARG_DEVICE",
    "LLAMA_ARG_MAIN_GPU",
    "LLAMA_ARG_SPLIT_MODE",
    "LLAMA_ARG_OVERRIDE_TENSOR",
    "LLAMA_ARG_N_GPU_LAYERS_DRAFT",
    "LLAMA_ARG_MMPROJ_OFFLOAD",
    "GGML_BACKEND_PATH",
];

pub(crate) struct Placement<'a> {
    pub(crate) gpu_layers: Option<i64>,
    pub(crate) gpus: usize,
    pub(crate) tensor_split: bool,
    pub(crate) n_cpu_moe: Option<u32>,
    pub(crate) extra_args: &'a [String],
    pub(crate) model_env: &'a [(OsString, OsString)],
    pub(crate) env: &'a dyn Fn(&str) -> Option<OsString>,
}

pub(crate) fn gateway_env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

impl<'a> Placement<'a> {
    pub(crate) fn of_load(
        gpu_layers: Option<i64>,
        options: &'a LoadOptions,
        env: &'a dyn Fn(&str) -> Option<OsString>,
    ) -> Self {
        Self {
            gpu_layers,
            gpus: options.gpus,
            tensor_split: options.tensor_split,
            n_cpu_moe: None,
            extra_args: &options.extra_args,
            model_env: &options.env,
            env,
        }
    }

    fn variable(&self, name: &str) -> Option<OsString> {
        self.model_env
            .iter()
            .rev()
            .find(|(set, _)| set.to_str().is_some_and(|set| same_env_var(set, name)))
            .map(|(_, value)| value.clone())
            .or_else(|| (self.env)(name))
    }
}

pub(crate) fn automatic(record: &Record) -> bool {
    record.backend_choice_unavailable
        || record
            .backend_choice
            .as_deref()
            .is_none_or(|choice| choice == "auto")
}

fn unplaced(placement: &Placement<'_>) -> bool {
    placement.gpus == 0
        && !placement.tensor_split
        && placement.n_cpu_moe.is_none_or(|n| n == 0)
        && !placement.extra_args.iter().any(|arg| places_by_hand(arg))
        && !VARIABLES.iter().any(|name| {
            placement
                .variable(name)
                .is_some_and(|value| !value.is_empty())
        })
}

pub(crate) fn automatic_placement(placement: &Placement<'_>) -> bool {
    placement.gpu_layers.is_none() && unplaced(placement)
}

pub(crate) fn kept_placement(placement: &Placement<'_>) -> bool {
    matches!(placement.gpu_layers, None | Some(0)) && unplaced(placement)
}

fn places_by_hand(arg: &str) -> bool {
    if !arg.starts_with('-') {
        return false;
    }
    let option = arg.split_once('=').map_or(arg, |(option, _)| option);
    let option = option.replace('_', "-");
    OPTIONS.contains(&option.as_str())
}

pub(crate) fn hard_crash(code: Option<i32>, signal: Option<i32>) -> bool {
    if cfg!(windows) {
        return code.is_some_and(|code| {
            let code = u32::from_ne_bytes(code.to_ne_bytes());
            code >= 0xC000_0000 || code == 3
        });
    }
    let bus = if cfg!(target_os = "linux") { 7 } else { 10 };
    signal.is_some_and(|signal| [4, 6, 8, 11, bus].contains(&signal))
}

#[cfg(test)]
#[path = "fallback-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "fallback-copy-tests.rs"]
mod copy_tests;

#[cfg(test)]
#[path = "fallback-leftovers-tests.rs"]
mod leftovers_tests;

#[cfg(test)]
#[path = "fallback-limits-tests.rs"]
mod limits_tests;

#[cfg(test)]
#[path = "fallback-when-tests.rs"]
mod when_tests;
