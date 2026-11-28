//! The public address through Cloudflare (S-3.21, S-3.22; feature 27,
//! milestones 18.5 and 18.6; the owner's decision 618 for this area).
//!
//! `[server] public_tunnel` is off by default and nothing here turns it
//! on: only the owner does, by a hand edit or from the Settings page with
//! the sign-in cookie (the settings routes check that). When it is on,
//! [`Tunnel::start`] gets the program ([`download`] the first time),
//! listens on a loopback port of its own ([`listener`]), runs `cloudflared`
//! as a quick tunnel to it ([`run`]) and takes the
//! `https://<name>.trycloudflare.com` address it reports ([`address`]).
//! Requests through that listener count as from another computer and
//! always need the key (`http::Listener::Public`). The tunnel stops when it
//! is turned off at apply, and when the Gateway stops (S-1.24); if
//! `cloudflared` ends by itself, the state is `failed` with the reason and
//! a log line says so, until the next apply or start. Until the wrong-key
//! slow-down is built it is [`locked`] (decision 621): nothing starts it.

pub(crate) mod address;
pub(crate) mod download;
mod listener;
pub(crate) mod locked;
pub(crate) mod run;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use schemars::JsonSchema;
use serde::Serialize;
use tokio::sync::watch;

use crate::http::Gate;

/// How often a running tunnel's program is looked at, to notice it ended.
const WATCH_EVERY: Duration = Duration::from_millis(500);

/// The tunnel's state, as `GET /admin/config` reports it (S-3.21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    /// Not running.
    Off,
    /// Being downloaded or started.
    Starting,
    /// Running, at `address`.
    Running,
    /// It could not start at start-up, or ended by itself; see `error`.
    Failed,
}

/// `server.public_tunnel`'s report in `GET /admin/config` (S-3.21).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct Report {
    /// `off`, `starting`, `running` or `failed`.
    pub(crate) state: State,
    /// The public address while running, else null.
    pub(crate) address: Option<String>,
    /// Why it failed, while failed; why it was not started, while it is
    /// on in the file but locked (decision 621); else null.
    pub(crate) error: Option<String>,
}

/// What runs while the tunnel is up.
#[derive(Debug)]
struct Up {
    /// `cloudflared`.
    process: Arc<run::Process>,
    /// Ends the public address's listener.
    close: watch::Sender<bool>,
}

/// The state, and what runs.
#[derive(Debug)]
struct Inner {
    report: Report,
    up: Option<Up>,
    /// `cloudflared` while it starts, so a stop ends it at once.
    starting: Option<Arc<run::Process>>,
    /// Counts the starts, so a late watcher never touches a newer one.
    generation: u64,
}

/// The public address; one per Gateway.
#[derive(Debug)]
pub(crate) struct Tunnel {
    inner: Mutex<Inner>,
    /// `<home>/.runvil/cloudflared`, where the program is kept.
    folder: PathBuf,
    /// GitHub's API address (`RUNVIL_GITHUB_API_URL`), for the download.
    github_api: Option<String>,
    /// How long the program gets to report its address.
    limit: Duration,
    /// Whether it may not be turned on yet (decision 621, [`locked`]).
    locked: bool,
}

impl Tunnel {
    /// Off, keeping the program in `folder`, downloading it from GitHub at
    /// `github_api` (GitHub itself when `None`).
    pub(crate) fn new(folder: PathBuf, github_api: Option<String>) -> Self {
        Self::with_limit(folder, github_api, run::ADDRESS_LIMIT)
    }

    /// The same, giving the program `limit` to report its address.
    pub(crate) fn with_limit(folder: PathBuf, github_api: Option<String>, limit: Duration) -> Self {
        Self {
            inner: Mutex::new(Inner {
                report: Report {
                    state: State::Off,
                    address: None,
                    error: None,
                },
                up: None,
                starting: None,
                generation: 0,
            }),
            folder,
            github_api,
            limit,
            locked: locked::is_locked(&|name| std::env::var_os(name)),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The report now.
    pub(crate) fn report(&self) -> Report {
        self.lock().report.clone()
    }

    /// Whether it may not be turned on yet (decision 621): nothing starts
    /// it, and an edit that turns it on is refused.
    pub(crate) fn locked(&self) -> bool {
        self.locked
    }

    /// Whether it is running or starting.
    pub(crate) fn is_up(&self) -> bool {
        matches!(self.lock().report.state, State::Running | State::Starting)
    }

    /// Whether `authority` (a `Host` value) is the public address's own
    /// name while it runs: the name, letter case ignored, with no port or
    /// `:443` (S-3.5, S-3.22).
    pub(crate) fn admits_host(&self, authority: &[u8]) -> bool {
        let inner = self.lock();
        let (State::Running, Some(address)) = (inner.report.state, &inner.report.address) else {
            return false;
        };
        let name = address::host(address).as_bytes();
        let authority = authority.trim_ascii();
        let authority = authority.strip_suffix(b":443").unwrap_or(authority);
        authority.eq_ignore_ascii_case(name)
    }

    /// Whether `origin` (an `Origin` value) is the public address while it
    /// runs (S-3.18).
    pub(crate) fn is_origin(&self, origin: &[u8]) -> bool {
        let inner = self.lock();
        matches!(
            (inner.report.state, &inner.report.address),
            (State::Running, Some(address)) if origin.trim_ascii().eq_ignore_ascii_case(address.as_bytes())
        )
    }

    /// Starts the tunnel, for `gate`'s routes: the program (downloaded the
    /// first time), its listener and `cloudflared`, waiting for the
    /// address. The address, or why it could not start (it is then off
    /// again). Starting a running tunnel changes nothing.
    pub(crate) async fn start(self: &Arc<Self>, gate: &Arc<Gate>) -> Result<String, String> {
        self.start_counted(gate).await.0
    }

    /// [`Tunnel::start`], with the start's generation. While it is locked
    /// (decision 621) nothing starts, whoever asks: it stays `off`, with
    /// why as its `error`.
    async fn start_counted(self: &Arc<Self>, gate: &Arc<Gate>) -> (Result<String, String>, u64) {
        if self.locked {
            self.lock().report.error = Some(locked::MESSAGE.to_owned());
            return (Err(locked::MESSAGE.to_owned()), 0);
        }
        let generation = match self.begin() {
            Ok(generation) => generation,
            Err(address) => return (Ok(address), 0),
        };
        let started = self.bring_up(gate, generation).await;
        (self.started(started, generation), generation)
    }

    /// Marks a start begun: its generation, or the address when it runs
    /// already.
    fn begin(&self) -> Result<u64, String> {
        let mut inner = self.lock();
        if let (State::Running, Some(address)) = (inner.report.state, &inner.report.address) {
            return Err(address.clone());
        }
        inner.generation += 1;
        inner.report = Report {
            state: State::Starting,
            address: None,
            error: None,
        };
        Ok(inner.generation)
    }

    /// Keeps `process`, of the start `generation`, where [`Tunnel::stop`]
    /// ends it at once; false (and nothing kept) when that start is no
    /// longer the current one.
    fn register(&self, generation: u64, process: &Arc<run::Process>) -> bool {
        let mut inner = self.lock();
        if inner.generation != generation {
            return false;
        }
        inner.starting = Some(Arc::clone(process));
        true
    }

    /// Ends the start `generation`: whether it is still the current one;
    /// only then is the process it kept let go, so a start a stop overtook
    /// never touches a newer start's.
    #[cfg(test)]
    fn finish(&self, generation: u64) -> bool {
        finish(&mut self.lock(), generation)
    }

    /// Takes the outcome of the start `generation` into the state.
    fn started(
        self: &Arc<Self>,
        started: Result<(Up, String), String>,
        generation: u64,
    ) -> Result<String, String> {
        // One lock from the check to the new state, so no stop comes between.
        let mut inner = self.lock();
        if !finish(&mut inner, generation) {
            // Stopped meanwhile: what started is ended as it drops.
            return Err("the public address was turned off while it started".to_owned());
        }
        match started {
            Ok((up, address)) => {
                let process = Arc::clone(&up.process);
                inner.up = Some(up);
                inner.report = Report {
                    state: State::Running,
                    address: Some(address.clone()),
                    error: None,
                };
                drop(inner);
                tracing::info!("the public address is running: {address}");
                self.watch(process, generation);
                Ok(address)
            }
            Err(why) => {
                inner.report.state = State::Off;
                Err(why)
            }
        }
    }

    /// The program, its listener and `cloudflared` running, with the
    /// address. The program is checked against its record first, and
    /// downloaded when it is missing or does not match ([`download::ensure`]).
    /// While it waits for the address, `cloudflared` is kept where
    /// [`Tunnel::stop`] ends it at once, if the start `generation` is still
    /// the current one.
    async fn bring_up(&self, gate: &Arc<Gate>, generation: u64) -> Result<(Up, String), String> {
        let program = download::ensure(self.github_api.as_deref(), &self.folder).await?;
        let bound = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|error| format!("cannot listen on this computer: {error}"))?;
        let port = bound
            .local_addr()
            .map_err(|error| format!("cannot read the listener's port: {error}"))?
            .port();
        let (process, lines) = run::spawn(&program, port)?;
        let process = Arc::new(process);
        if !self.register(generation, &process) {
            process.end();
            return Err("the public address was turned off while it started".to_owned());
        }
        let address = match run::address(lines, self.limit).await {
            Ok(address) => address,
            Err(why) => {
                process.end();
                return Err(why);
            }
        };
        let close = listener::serve(gate, bound).map_err(|error| error.to_string())?;
        Ok((Up { process, close }, address))
    }

    /// Notices `process` ending by itself: the state is then `failed`.
    fn watch(self: &Arc<Self>, process: Arc<run::Process>, generation: u64) {
        let tunnel = Arc::downgrade(self);
        drop(tokio::spawn(async move {
            loop {
                tokio::time::sleep(WATCH_EVERY).await;
                let Some(tunnel) = tunnel.upgrade() else {
                    return;
                };
                if tunnel.lock().generation != generation {
                    return;
                }
                if let Some(why) = process.ended() {
                    tunnel.failed(generation, why);
                    return;
                }
            }
        }));
    }

    /// At start-up: when `on` in the file (S-3.21), starts it off the
    /// runtime's thread (the download writes to disk); a failure leaves it
    /// `failed` with the reason and a log line, and the Gateway serves on.
    /// While it is locked (decision 621) nothing starts: it stays `off`,
    /// with why as its `error` and a log line.
    pub(crate) fn launch(self: &Arc<Self>, gate: &Arc<Gate>, on: bool) {
        if !on {
            return;
        }
        if self.locked {
            tracing::warn!(
                "gateway.toml turns the public address on, but it was not started: {}",
                locked::MESSAGE
            );
            self.lock().report.error = Some(locked::MESSAGE.to_owned());
            return;
        }
        let (tunnel, gate) = (Arc::clone(self), Arc::clone(gate));
        let runtime = tokio::runtime::Handle::current();
        drop(tokio::task::spawn_blocking(move || {
            if let (Err(why), generation) = runtime.block_on(tunnel.start_counted(&gate)) {
                tunnel.failed_at_launch(generation, why);
            }
        }));
    }

    /// The start `generation` at start-up failed for `why`: `failed`, with
    /// a log line, unless a stop came since (turned off at apply, or the
    /// Gateway stopping): then it stays `off`, with no error.
    fn failed_at_launch(&self, generation: u64, why: String) {
        let mut inner = self.lock();
        if inner.generation != generation || inner.report.state != State::Off {
            return;
        }
        tracing::error!("the public address could not start: {why}; serving this computer only");
        inner.report.state = State::Failed;
        inner.report.error = Some(why);
    }

    /// Shows it running at `address`, with nothing running (tests of the
    /// requests through it).
    #[cfg(test)]
    pub(crate) fn running_for_tests(&self, address: &str) {
        self.lock().report = Report {
            state: State::Running,
            address: Some(address.to_owned()),
            error: None,
        };
    }

    /// Marks the start `generation` failed for `why`, if it is still the
    /// current one, ending what runs.
    fn failed(&self, generation: u64, why: String) {
        let mut inner = self.lock();
        if inner.generation != generation {
            return;
        }
        tracing::error!("the public address stopped: {why}; serving this computer only");
        if let Some(up) = inner.up.take() {
            let _ = up.close.send(true);
        }
        inner.report = Report {
            state: State::Failed,
            address: None,
            error: Some(why),
        };
    }

    /// Stops the tunnel: `cloudflared` is ended, also while it starts, and
    /// its listener closed, never waiting. Nothing when it is off.
    pub(crate) fn stop(&self) {
        let mut inner = self.lock();
        inner.generation += 1;
        let up = inner.up.take();
        let starting = inner.starting.take();
        inner.report = Report {
            state: State::Off,
            address: None,
            error: None,
        };
        drop(inner);
        // One still starting is ended now, not after its wait for the address.
        if let Some(process) = starting {
            process.end();
        }
        if let Some(up) = up {
            up.process.end();
            let _ = up.close.send(true);
            tracing::info!("the public address is stopped");
        }
    }
}

/// The method `finish`, for a caller that already holds the lock.
fn finish(inner: &mut Inner, generation: u64) -> bool {
    let current = inner.generation == generation;
    if current {
        inner.starting = None;
    }
    current
}

#[cfg(test)]
#[path = "tunnel-tests.rs"]
mod tests;
