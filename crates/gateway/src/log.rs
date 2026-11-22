//! The Gateway's own log (C-12.5, S-21.1): `<home>/.runvil/logs/gateway.log`
//! and standard output, with keys hidden from every line (S-3.15).
//!
//! Logging starts only once this launch holds the instance lock (S-1.1
//! step 3, DECISIONS.md D-105): the previous runs' files are rotated
//! (`gateway.log` to `gateway.log.1`, and so on, five kept) and
//! `gateway.log` is written from then on. Before that (a launch that lost
//! the lock and waits, or a failure before step 3) lines go to standard
//! error only, so a second launch leaves the running Gateway's log alone.
//! `RUST_LOG` sets how much is written; the default is `info`.

pub(crate) mod mask;

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use tracing::Subscriber;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::Layer as _;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt as _;

use crate::startup::places::Places;

/// How many previous runs' logs are kept (S-21.1).
pub(crate) const KEPT_LOGS: usize = 5;

/// Values hidden from every log line by their exact text, such as the
/// Gateway's own key once the settings are read.
#[derive(Clone, Default)]
pub(crate) struct Secrets(Arc<RwLock<Vec<String>>>);

impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secrets(<redacted>)")
    }
}

impl Secrets {
    /// Hides `value` from every line logged from now on.
    pub(crate) fn hide(&self, value: &str) {
        if value.is_empty() {
            return;
        }
        let mut values = self.0.write().unwrap_or_else(PoisonError::into_inner);
        if !values.iter().any(|known| known == value) {
            values.push(value.to_owned());
        }
    }

    fn values(&self) -> Vec<String> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Where lines go.
#[derive(Debug)]
enum Out {
    /// Logging has not started (S-1.1 steps 1 and 2): standard error only.
    StandardError,
    /// Logging has started: the log file, when it could be opened, and
    /// standard output.
    Log(Option<File>),
}

/// Where log lines go: standard error until [`Sink::start`], then the log
/// file and standard output. Clones share where lines go.
#[derive(Debug, Clone)]
pub(crate) struct Sink {
    out: Arc<Mutex<Out>>,
    secrets: Secrets,
}

impl Sink {
    /// A sink that writes to standard error only, until [`Sink::start`];
    /// no file is touched.
    pub(crate) fn before_logging() -> Self {
        Self {
            out: Arc::new(Mutex::new(Out::StandardError)),
            secrets: Secrets::default(),
        }
    }

    /// Starts logging (S-1.1 step 3), for the holder of the instance lock
    /// only: the previous runs' files move up one place, so a new
    /// `gateway.log` is started (when the current file cannot be moved
    /// aside, it is kept and added to), and lines go to it and to standard
    /// output from now on. Started once; later calls do nothing. Returns
    /// the problems met, to be logged now that logging is on.
    pub(crate) fn start(&self, places: &Places) -> Vec<String> {
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(*out, Out::Log(_)) {
            return Vec::new();
        }
        let mut problems = Vec::new();
        if let Err(error) = fs::create_dir_all(&places.logs_dir) {
            problems.push(format!(
                "cannot make the logs folder {}: {error}",
                places.logs_dir.display()
            ));
        }
        problems.extend(rotate_logs(places));
        // Added to the end, never truncated: rotation has moved the previous
        // run's file aside, and when it could not, that file is continued.
        let file = match OpenOptions::new()
            .append(true)
            .create(true)
            .open(&places.log_file)
        {
            Ok(file) => Some(file),
            Err(error) => {
                problems.push(format!(
                    "cannot open the log file {}: {error}; logging to standard output only",
                    places.log_file.display()
                ));
                None
            }
        };
        *out = Out::Log(file);
        problems
    }

    /// The values this sink hides.
    pub(crate) fn secrets(&self) -> Secrets {
        self.secrets.clone()
    }

    /// The subscriber that formats events into this sink, at the level
    /// `rust_log` names (the value of `RUST_LOG`; `info` when unset). Also
    /// returns a warning when `rust_log` could not be read.
    pub(crate) fn subscriber(
        &self,
        rust_log: Option<&str>,
    ) -> (impl Subscriber + Send + Sync + 'static, Option<String>) {
        let default = || Targets::new().with_default(LevelFilter::INFO);
        let (filter, warning) = match rust_log.map(str::trim) {
            None | Some("") => (default(), None),
            Some(text) => match text.parse::<Targets>() {
                Ok(filter) => (filter, None),
                Err(error) => (
                    default(),
                    Some(format!(
                        "RUST_LOG={text:?} is not understood ({error}); logging at info"
                    )),
                ),
            },
        };
        let layer = tracing_subscriber::fmt::layer()
            .with_writer(self.clone())
            .with_ansi(false)
            .with_target(false)
            .with_filter(filter);
        (tracing_subscriber::registry().with(layer), warning)
    }

    /// Writes one event's text: each line with keys hidden, to standard
    /// error before logging starts, then to the file and to standard
    /// output. Failures are ignored: the streams may be the null device or
    /// missing, and a log line has nowhere else to go.
    fn emit(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let secrets = self.secrets.values();
        let text = String::from_utf8_lossy(bytes);
        let mut out = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            let (body, end) = line
                .strip_suffix('\n')
                .map_or((line, ""), |body| (body, "\n"));
            let body = body.strip_suffix('\r').unwrap_or(body);
            out.push_str(&mask::mask(body, &secrets));
            out.push_str(end);
        }
        let mut to = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        match &mut *to {
            Out::StandardError => {
                let mut stderr = io::stderr().lock();
                let _ = stderr.write_all(out.as_bytes());
                let _ = stderr.flush();
            }
            Out::Log(file) => {
                if let Some(file) = file {
                    let _ = file.write_all(out.as_bytes());
                    let _ = file.flush();
                }
                let mut stdout = io::stdout().lock();
                let _ = stdout.write_all(out.as_bytes());
                let _ = stdout.flush();
            }
        }
    }
}

impl<'a> MakeWriter<'a> for Sink {
    type Writer = EventWriter;

    fn make_writer(&'a self) -> Self::Writer {
        EventWriter {
            sink: self.clone(),
            buffer: Vec::new(),
        }
    }
}

/// Gathers one event's text and writes it when dropped, so each event's
/// lines are masked and written whole.
#[derive(Debug)]
pub(crate) struct EventWriter {
    sink: Sink,
    buffer: Vec<u8>,
}

impl Write for EventWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.buffer.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let bytes = std::mem::take(&mut self.buffer);
        self.sink.emit(&bytes);
        Ok(())
    }
}

impl Drop for EventWriter {
    fn drop(&mut self) {
        let bytes = std::mem::take(&mut self.buffer);
        self.sink.emit(&bytes);
    }
}

/// The subscriber for a run that only prints its lines (the install
/// command, S-1.6, S-13.16): each message as a plain line on standard
/// output, with no time, level or source, at `info`; no file is touched
/// (OVERNIGHT-DECISIONS.md 169).
pub(crate) fn plain_lines() -> impl Subscriber + Send + Sync + 'static {
    tracing_subscriber::fmt()
        .with_writer(io::stdout)
        .with_ansi(false)
        .without_time()
        .with_level(false)
        .with_target(false)
        .with_max_level(LevelFilter::INFO)
        .finish()
}

/// Moves `gateway.log.<n>` to `gateway.log.<n+1>` (the oldest is deleted)
/// and `gateway.log` to `gateway.log.1`. Returns the problems met.
fn rotate_logs(places: &Places) -> Vec<String> {
    let mut problems = Vec::new();
    let mut note = |action: &str, path: &std::path::Path, error: io::Error| {
        if error.kind() != io::ErrorKind::NotFound {
            problems.push(format!("cannot {action} {}: {error}", path.display()));
        }
    };
    let oldest = places.rotated_log(KEPT_LOGS);
    if let Err(error) = fs::remove_file(&oldest) {
        note("delete the oldest log", &oldest, error);
    }
    for n in (1..KEPT_LOGS).rev() {
        let from = places.rotated_log(n);
        if let Err(error) = fs::rename(&from, places.rotated_log(n + 1)) {
            note("rotate the log", &from, error);
        }
    }
    if let Err(error) = fs::rename(&places.log_file, places.rotated_log(1)) {
        note("rotate the log", &places.log_file, error);
    }
    problems
}

#[cfg(test)]
#[path = "log-tests.rs"]
mod tests;
