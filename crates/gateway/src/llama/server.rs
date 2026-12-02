//! One model server: starting it (S-1.7), waiting until it is ready
//! (S-1.10, S-1.11; a refusal of an option explained, S-11.17), reading what it reports (S-6.6, S-9.2) and stopping
//! it (S-1.20).
//!
//! The command line is the fixed start of S-1.7, then the load's own
//! options from the model's entry and the build's help
//! ([`super::options`]: context, request slots, layers, flash attention,
//! memory formats, batch sizes, memory options, longest reply, the
//! start-up defaults and, last, the model's `extra_args`), built in
//! [`command`]. The model server gets a new random key in `LLAMA_API_KEY`
//! only, then the load's environment (the memory variables S-11.10
//! removes, `CUDA_VISIBLE_DEVICES` for 0 layers, S-11.6, then the model's
//! `env`, S-11.23); its standard input is closed, both output streams
//! are read continuously into its log ([`super::output`]), it has no
//! console window, and it is tied to the Gateway's lifetime
//! ([`super::job`]). It is in the record of running model servers
//! ([`super::children`], S-1.14) from its start until it is stopped or let
//! go of; a model's `chat_template` is written for it at its start and
//! deleted when it stops ([`template_file`], S-11.18).

pub(crate) mod command;
mod props;
pub(crate) mod stopping;
pub(crate) mod template_file;

use std::path::Path;
use std::process::{Child, ExitStatus};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use super::children::{Entry, Record};
use super::fallback::{self, copy::Copy};
use super::models::Models;
use super::options::LoadOptions;
use super::output::{self, Output};
use super::{job, memory, port::Ports};
use crate::llama::install::percent;
use crate::progress::{Progress, Summary};
use props::props;
use stopping::Stopping;
use template_file::TemplateFile;

/// How often the health check is asked (S-1.10).
const HEALTH_EVERY: Duration = Duration::from_millis(250);
/// How long one health check may take (S-1.10).
const HEALTH_LIMIT: Duration = Duration::from_secs(2);
/// How long connecting to a model server may take (S-1.10).
const CONNECT_LIMIT: Duration = Duration::from_secs(5);
/// How long the last output is collected after a model server exits
/// during its load (S-1.10).
const COLLECT: Duration = Duration::from_millis(100);
/// How long a stopped model server gets to exit (S-1.20).
const STOP_WAIT: Duration = Duration::from_secs(5);
/// How long a second stop waits for the stop under way to end: its
/// [`STOP_WAIT`], and a second for the log line and the clean-up after it.
const SECOND_STOP_WAIT: Duration = Duration::from_secs(6);

/// The failure of a load cut short by the stop sequence; never logged.
pub(crate) const STOPPING: &str = "the Gateway is stopping";

/// The failure of a load an unload cancelled (S-10.9); never logged.
pub(crate) const CANCELLED: &str = "the load was cancelled";

/// How much the resident memory must pass its highest value by to count
/// as progress (S-1.11).
const MEMORY_STEP: u64 = 1024 * 1024;

/// The load time limits (S-1.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    /// `[timeouts] load_stall_seconds`.
    pub(crate) stall: Duration,
    /// `[timeouts] load_max_seconds`.
    pub(crate) max: Duration,
}

/// What one start needs.
#[derive(Debug, Clone)]
pub(crate) struct Launch<'a> {
    /// The model server program (S-13).
    pub(crate) program: &'a Path,
    /// The model's name.
    pub(crate) name: &'a str,
    /// Its model file.
    pub(crate) file: &'a Path,
    /// The load's options and environment (S-11.3).
    pub(crate) options: &'a LoadOptions,
    /// Its entry's `gpu_layers` as S-13.35's rule reads it: `None` for
    /// `"auto"`.
    pub(crate) gpu_layers: Option<i64>,
    /// Where its log file goes (S-1.12).
    pub(crate) logs_dir: &'a Path,
    /// The values hidden from its log by value (S-3.15).
    pub(crate) secrets: &'a crate::log::Secrets,
    /// The Gateway's ports (S-1.8, S-1.9).
    pub(crate) ports: &'a Ports,
    /// The time limits (S-1.11).
    pub(crate) limits: Limits,
    /// The load's `bytes_total` (S-10.22), for the progress text.
    pub(crate) bytes_total: u64,
    /// The progress summary (S-10.23).
    pub(crate) progress: &'a Progress,
    /// The record of running model servers (S-1.14).
    pub(crate) record: &'a Record,
    /// For a start on the card that may fall back (S-13.37): set to how
    /// it exited when it exited by itself during the load; its time limits
    /// end it with S-13.37's message.
    pub(crate) card: Option<&'a OnceLock<ExitStatus>>,
    /// For a replay on the processor: the copy it runs from (S-13.38).
    pub(crate) copy: Option<Arc<Copy>>,
}

/// A model server that answered its health check, and what it reported.
#[derive(Debug)]
pub(crate) struct Started {
    /// The process.
    pub(crate) server: Arc<Server>,
    /// The context it runs with, from its `/props`.
    pub(crate) context: Option<u32>,
    /// Its chat template, from its `/props` (S-6.6).
    pub(crate) template: Option<String>,
    /// Its port on `127.0.0.1` (S-1.8).
    pub(crate) port: u16,
    /// Its key (`LLAMA_API_KEY`).
    pub(crate) key: String,
}

/// A model server process the Gateway started.
#[derive(Debug)]
pub(crate) struct Server {
    name: String,
    child: Mutex<Child>,
    output: Output,
    /// Its stop (S-1.20).
    stopping: Stopping,
    /// Its entry in the record (S-1.14), removed when it is stopped or let
    /// go of.
    recorded: Option<(Record, Entry)>,
    /// Its processor-only copy, removed with its entry (S-13.38).
    copy: Option<Arc<Copy>>,
    /// The chat template file written for it (S-11.18).
    template: TemplateFile,
}

impl Server {
    /// A model server named `name` for the running `child`, not recorded,
    /// for unit tests.
    #[cfg(test)]
    pub(crate) fn for_tests(name: &str, child: Child) -> Self {
        Self {
            name: name.to_owned(),
            child: Mutex::new(child),
            output: Output::default(),
            stopping: Stopping::default(),
            recorded: None,
            copy: None,
            template: TemplateFile::default(),
        }
    }

    /// [`Self::for_tests`] with the chat template file `template`.
    #[cfg(test)]
    pub(crate) fn for_tests_with(name: &str, child: Child, template: TemplateFile) -> Self {
        Self {
            name: name.to_owned(),
            child: Mutex::new(child),
            output: Output::default(),
            stopping: Stopping::default(),
            recorded: None,
            copy: None,
            template,
        }
    }

    /// Deletes the chat template file written for it, if any (S-11.18).
    pub(crate) fn remove_template(&self) {
        self.template.remove();
    }

    /// Its output.
    pub(crate) fn output(&self) -> &Output {
        &self.output
    }

    /// Its process id.
    pub(crate) fn pid(&self) -> u32 {
        self.child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .id()
    }

    /// How it exited, if it has.
    pub(crate) fn exited(&self) -> Option<ExitStatus> {
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        child.try_wait().ok().flatten()
    }

    /// Its resident memory in bytes, when it can be read (S-1.11).
    pub(crate) fn resident(&self) -> Option<u64> {
        let child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        memory::resident(&child)
    }

    /// Whether the Gateway stopped it.
    pub(crate) fn was_stopped(&self) -> bool {
        self.stopping.begun()
    }

    /// Ends it at once and waits up to 5 seconds for it to exit (S-1.20),
    /// then removes its record entry (S-1.14). One that already exited is
    /// left alone. A second stop ends nothing more: it waits (up to
    /// [`SECOND_STOP_WAIT`]) for the stop under way to end, so the stop
    /// sequence never returns while one is still being stopped (S-1.24).
    pub(crate) fn stop(&self) {
        if !self.stopping.begin(SECOND_STOP_WAIT) {
            return;
        }
        let exited = self.end();
        self.template.remove();
        self.stopped_after(exited);
        self.stopping.end();
    }

    /// After a stop: its record entry is removed once it has `exited`; one
    /// still running keeps it, so the next start can stop it (S-1.15,
    /// OVERNIGHT-DECISIONS.md 158).
    fn stopped_after(&self, exited: bool) {
        if exited {
            self.forget();
        }
    }

    /// Removes its record entry (S-1.14) and its processor-only copy
    /// (S-13.38).
    fn forget(&self) {
        if let Some((record, entry)) = &self.recorded {
            record.remove(entry);
        }
        fallback::copy::remove_if(self.copy.as_deref());
    }

    /// [`Self::stop`]'s ending of the process; whether it has exited.
    fn end(&self) -> bool {
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(child.try_wait(), Ok(Some(_))) {
            return true;
        }
        let _ = child.kill();
        let deadline = Instant::now() + STOP_WAIT;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => {
                    tracing::info!("llama-server stopped for model \"{}\"", self.name);
                    return true;
                }
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => {
                    tracing::warn!(
                        "llama-server for model \"{}\" did not exit within {} seconds of being stopped",
                        self.name,
                        STOP_WAIT.as_secs()
                    );
                    return false;
                }
            }
        }
    }
}

impl Drop for Server {
    /// A model server the Gateway lets go of without stopping it is ended
    /// the same way, by its handle (S-1.20), and its record entry removed
    /// (S-1.14): also when it died on its own and the Gateway, having
    /// noticed (S-1.18), lets go of it.
    fn drop(&mut self) {
        if self.stopping.begun() {
            return;
        }
        let child = self.child.get_mut().unwrap_or_else(PoisonError::into_inner);
        if matches!(child.try_wait(), Ok(None)) {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.forget();
    }
}

/// Starts the model server of `launch` (S-1.7), tells `models` of the
/// process, and waits until it is ready (S-1.10, S-1.11). On failure the
/// process is stopped and the reason returned.
pub(crate) async fn start(launch: &Launch<'_>, models: &Models) -> Result<Started, String> {
    let name = launch.name;
    if !launch.file.is_file() {
        return Err(format!(
            "model \"{name}\": file not found: {}",
            launch.file.display()
        ));
    }
    let port = launch
        .ports
        .pick()
        .map_err(|reason| format!("model \"{name}\": {reason}"))?;
    let key = crate::settings::new_key().map_err(|error| format!("model \"{name}\": {error}"))?;
    // Written now, for this start (S-11.18); deleted again if it fails.
    let (own, template) = template_file::put(name, launch.options);
    let args = command::arguments(name, launch.file, port, &own);
    let args = fallback::processor_options(launch.copy.is_some(), args);
    let mut command_line = launch.program.display().to_string();
    for arg in &args {
        command_line.push(' ');
        command_line.push_str(&arg.to_string_lossy());
    }
    let mut command = command::command(
        launch.program,
        &args,
        &key,
        (&launch.options.removed_env, &launch.options.env),
    );
    // Until `models` knows of it, the stop sequence waits for this start;
    // once the stop has begun, none starts (S-1.24).
    let Some(under_way) = models.start_under_way() else {
        return Err(STOPPING.to_owned());
    };
    let mut child = job::spawn_tied(&mut command).map_err(|error| match error {
        job::SpawnError::Start(error) => format!(
            "model \"{name}\": could not start {}: {error}",
            launch.program.display()
        ),
        resume @ job::SpawnError::Resume(_) => format!("model \"{name}\": {resume}"),
    })?;
    // Recorded right after it starts, before it is ready (S-1.14).
    let entry = Entry::of(&child, launch.program);
    launch.record.add(&entry);
    #[cfg(test)]
    models.held_start();
    let output = Output::create(
        &output::log_path(launch.logs_dir, name, port),
        &command_line,
        launch.secrets,
    );
    if let Some(stdout) = child.stdout.take() {
        output.read(stdout);
    }
    if let Some(stderr) = child.stderr.take() {
        output.read(stderr);
    }
    tracing::info!("starting llama-server for model \"{name}\" on port {port}");
    let server = Arc::new(Server {
        name: name.to_owned(),
        child: Mutex::new(child),
        output,
        stopping: Stopping::default(),
        recorded: Some((launch.record.clone(), entry)),
        copy: launch.copy.clone(),
        template,
    });
    models.started(name, &server);
    drop(under_way);
    let waited = wait_until_ready(launch, models, &server, port, &key).await;
    if let Err(reason) = waited {
        server.stop();
        return Err(reason);
    }
    tracing::info!("llama-server is ready for model \"{name}\" on port {port}");
    let (context, template) = props(name, port, &key).await;
    Ok(Started {
        server,
        context,
        template,
        port,
        key,
    })
}

/// A client for one model server: no proxy, and S-1.10's limits.
fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(CONNECT_LIMIT)
        .timeout(HEALTH_LIMIT)
        .build()
        .map_err(|error| format!("cannot make an HTTP client ({error})"))
}

/// Asks `GET /health` every 250 ms until it answers 2xx (S-1.10), failing
/// when the process exits, when no progress is seen for the stall limit or
/// the whole load passes its limit (S-1.11), when an unload cancels the
/// load (S-10.9), or when the Gateway stops. Progress is a new output line,
/// or the resident memory passing its highest value by more than 1 MiB;
/// that value is the model's loaded bytes (S-10.22) and, below the total,
/// the percent of the progress text (S-10.23).
async fn wait_until_ready(
    launch: &Launch<'_>,
    models: &Models,
    server: &Server,
    port: u16,
    key: &str,
) -> Result<(), String> {
    let name = launch.name;
    let client = client().map_err(|reason| format!("model \"{name}\": {reason}"))?;
    let url = format!("http://127.0.0.1:{port}/health");
    let began = Instant::now();
    let mut progressed = began;
    let mut lines = server.output().count();
    let mut highest = 0u64;
    loop {
        if models.is_stopping() {
            return Err(STOPPING.to_owned());
        }
        if models.is_cancelled(name) {
            return Err(CANCELLED.to_owned());
        }
        if let Some(status) = server.exited() {
            let _ = launch.card.map(|exit| exit.set(status));
            tokio::time::sleep(COLLECT).await;
            // The model server refusing an option is explained (S-11.17).
            let message = server.output().refusal().unwrap_or_else(|| {
                format!("model \"{name}\": llama-server exited during load ({status}).")
            });
            return Err(server.output().quoted(&message));
        }
        let asked = client.get(&url).bearer_auth(key).send().await;
        if asked.is_ok_and(|answer| answer.status().is_success()) {
            return Ok(());
        }
        let now = Instant::now();
        let count = server.output().count();
        if count > lines {
            lines = count;
            progressed = now;
        }
        if let Some(resident) = server.resident()
            && resident > highest.saturating_add(MEMORY_STEP)
        {
            highest = resident;
            progressed = now;
            loaded(launch, models, highest);
        }
        let card = launch.card.is_some();
        if now.duration_since(progressed) >= launch.limits.stall {
            let generic = format!(
                "model \"{name}\": llama-server showed no sign of loading progress for {} s.",
                launch.limits.stall.as_secs()
            );
            let message = fallback::limit_message(card, name, fallback::NO_PROGRESS, generic);
            return Err(server.output().quoted(&message));
        }
        if now.duration_since(began) >= launch.limits.max {
            let generic = format!(
                "model \"{name}\": llama-server was not ready after {} s.",
                launch.limits.max.as_secs()
            );
            let message = fallback::limit_message(card, name, fallback::STARTUP_LIMIT, generic);
            return Err(server.output().quoted(&message));
        }
        tokio::time::sleep(HEALTH_EVERY).await;
    }
}

/// The model of `launch` has `bytes` in memory: its loaded bytes, and the
/// progress text with the percent while that is below the total (S-10.23).
fn loaded(launch: &Launch<'_>, models: &Models, bytes: u64) {
    models.loaded_bytes(launch.name, bytes);
    let total = launch.bytes_total;
    if total > 0 && bytes < total {
        launch.progress.set(Summary {
            busy: true,
            text: format!("Starting {} {}%", launch.name, percent(bytes, total)),
        });
    }
}

#[cfg(test)]
#[path = "server-tests.rs"]
mod tests;
