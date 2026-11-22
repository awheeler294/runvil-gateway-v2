//! One model server: starting it (S-1.7), waiting until it is ready
//! (S-1.10, S-1.11), reading what it reports (S-6.6, S-9.2) and stopping
//! it (S-1.20).
//!
//! The command line is the fixed start of S-1.7, then the MVP's load
//! options: `-c <context>` when the model's entry sets `context` (S-11.4),
//! `--fit on`, llama.cpp's own fitting, because the MVP makes no fitting
//! plan (S-11.6, S-12), then the options that depend on the build's help
//! ([`super::help`]): flash attention and the memory formats (S-11.8) and
//! the start-up defaults (S-11.11). The model server gets a new random key in
//! `LLAMA_API_KEY` only, its standard input is closed, both output streams
//! are read continuously into its log ([`super::output`]), it has no
//! console window, and it is tied to the Gateway's lifetime
//! ([`super::job`]). It is in the record of running model servers
//! ([`super::children`], S-1.14) from its start until it is stopped or let
//! go of.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::children::{Entry, Record};
use super::models::Models;
use super::output::{self, Output};
use super::{job, memory, port::Ports};
use crate::llama::install::percent;
use crate::progress::{Progress, Summary};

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
#[derive(Debug)]
pub(crate) struct Launch<'a> {
    /// The model server program (S-13).
    pub(crate) program: &'a Path,
    /// The model's name.
    pub(crate) name: &'a str,
    /// Its model file.
    pub(crate) file: &'a Path,
    /// `context` from its entry (S-11.4).
    pub(crate) context: Option<u32>,
    /// Where its log file goes (S-1.12).
    pub(crate) logs_dir: &'a Path,
    /// The Gateway's ports (S-1.8, S-1.9).
    pub(crate) ports: &'a Ports,
    /// The time limits (S-1.11).
    pub(crate) limits: Limits,
    /// The options that depend on the build (S-11.8, S-11.11), last.
    pub(crate) build_options: &'a [OsString],
    /// The load's `bytes_total` (S-10.22), for the progress text.
    pub(crate) bytes_total: u64,
    /// The progress summary (S-10.23).
    pub(crate) progress: &'a Progress,
    /// The record of running model servers (S-1.14).
    pub(crate) record: &'a Record,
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
    stopped: AtomicBool,
    /// Its entry in the record (S-1.14), removed when it is stopped or let
    /// go of.
    recorded: Option<(Record, Entry)>,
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
            stopped: AtomicBool::new(false),
            recorded: None,
        }
    }

    /// Its output.
    pub(crate) fn output(&self) -> &Output {
        &self.output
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
        self.stopped.load(Ordering::Relaxed)
    }

    /// Ends it at once and waits up to 5 seconds for it to exit (S-1.20),
    /// then removes its record entry (S-1.14). One that already exited is
    /// left alone; a second stop does nothing.
    pub(crate) fn stop(&self) {
        if self.stopped.swap(true, Ordering::Relaxed) {
            return;
        }
        let exited = self.end();
        self.stopped_after(exited);
    }

    /// After a stop: its record entry is removed once it has `exited`; one
    /// still running keeps it, so the next start can stop it (S-1.15,
    /// OVERNIGHT-DECISIONS.md 158).
    fn stopped_after(&self, exited: bool) {
        if exited {
            self.forget();
        }
    }

    /// Removes its record entry (S-1.14).
    fn forget(&self) {
        if let Some((record, entry)) = &self.recorded {
            record.remove(entry);
        }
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
        if self.stopped.load(Ordering::Relaxed) {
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

/// The model server's command line (S-1.7, S-11.4, S-11.6), ending with
/// `build_options` (S-11.8, S-11.11).
pub(crate) fn arguments(
    name: &str,
    file: &Path,
    port: u16,
    context: Option<u32>,
    build_options: &[OsString],
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["-m".into(), file.as_os_str().to_owned()];
    for arg in ["--host", "127.0.0.1", "--port"] {
        args.push(arg.into());
    }
    args.push(port.to_string().into());
    args.push("--alias".into());
    args.push(name.into());
    args.push("--jinja".into());
    args.push("--no-webui".into());
    if let Some(context) = context {
        args.push("-c".into());
        args.push(context.to_string().into());
    }
    args.push("--fit".into());
    args.push("on".into());
    args.extend_from_slice(build_options);
    args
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
    let args = arguments(
        name,
        launch.file,
        port,
        launch.context,
        launch.build_options,
    );
    let mut command_line = launch.program.display().to_string();
    for arg in &args {
        command_line.push(' ');
        command_line.push_str(&arg.to_string_lossy());
    }
    let mut command = Command::new(launch.program);
    command
        .args(&args)
        .env("LLAMA_API_KEY", &key)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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
    let output = Output::create(
        &output::log_path(launch.logs_dir, name, port),
        &command_line,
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
        stopped: AtomicBool::new(false),
        recorded: Some((launch.record.clone(), entry)),
    });
    models.started(name, &server);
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
            tokio::time::sleep(COLLECT).await;
            return Err(server.output().quoted(&format!(
                "model \"{name}\": llama-server exited during load ({status})."
            )));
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
        if now.duration_since(progressed) >= launch.limits.stall {
            return Err(server.output().quoted(&format!(
                "model \"{name}\": llama-server showed no sign of loading progress for {} s.",
                launch.limits.stall.as_secs()
            )));
        }
        if now.duration_since(began) >= launch.limits.max {
            return Err(server.output().quoted(&format!(
                "model \"{name}\": llama-server was not ready after {} s.",
                launch.limits.max.as_secs()
            )));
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

/// How many times `/props` is asked before giving up.
const PROPS_TRIES: usize = 3;

/// The context size and chat template a ready model server reports in its
/// `/props` (`default_generation_settings.n_ctx`, `chat_template`), asked
/// up to [`PROPS_TRIES`] times, [`HEALTH_EVERY`] apart, each within
/// [`HEALTH_LIMIT`]. When it still cannot be read, a warning naming the
/// model is logged and both are `None`.
async fn props(name: &str, port: u16, key: &str) -> (Option<u32>, Option<String>) {
    let mut reason = String::new();
    for try_number in 1..=PROPS_TRIES {
        if try_number > 1 {
            tokio::time::sleep(HEALTH_EVERY).await;
        }
        match props_once(port, key).await {
            Ok(bytes) => return read_props(&bytes),
            Err(why) => reason = why,
        }
    }
    tracing::warn!(
        "model \"{name}\": could not read llama-server's /props ({reason}); its context and chat template are unknown"
    );
    (None, None)
}

/// One ask of `/props`: its body, or why not.
async fn props_once(port: u16, key: &str) -> Result<Vec<u8>, String> {
    let client = client()?;
    let url = format!("http://127.0.0.1:{port}/props");
    let answer = client
        .get(&url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = answer.status();
    if !status.is_success() {
        return Err(format!("it answered {}", status.as_u16()));
    }
    let bytes = answer.bytes().await.map_err(|error| error.to_string())?;
    Ok(bytes.to_vec())
}

/// [`props`]'s reading of the body `bytes`.
pub(crate) fn read_props(bytes: &[u8]) -> (Option<u32>, Option<String>) {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return (None, None);
    };
    let context = value["default_generation_settings"]["n_ctx"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0);
    let template = value["chat_template"]
        .as_str()
        .filter(|template| !template.is_empty())
        .map(str::to_owned);
    (context, template)
}

#[cfg(test)]
#[path = "server-tests.rs"]
mod tests;
