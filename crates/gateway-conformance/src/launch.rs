//! Starting the built executable in a test home, and stopping only what was
//! started, by its handle (R-43).

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::places::check_inside;
use crate::{
    HarnessError, TestHome, gateway_environment, gateway_exe, gateway_places, github_is_local,
};

/// How often a running process is looked at while waiting for it.
const POLL: Duration = Duration::from_millis(20);

/// A finished Gateway: how it exited and what it printed.
#[derive(Debug, Clone)]
pub struct Finished {
    /// How it exited.
    pub status: ExitStatus,
    /// Its standard output.
    pub stdout: String,
    /// Its standard error.
    pub stderr: String,
}

/// How to start the built `runvil-gateway` in a [`TestHome`].
#[derive(Debug)]
pub struct GatewayCommand<'home> {
    home: &'home TestHome,
    args: Vec<OsString>,
    overrides: Vec<(OsString, OsString)>,
    check_places: bool,
    first_run: bool,
    real_network: bool,
    style: Style,
}

/// The test runner's variable that allows tests to reach the real GitHub
/// and Hugging Face (REQUIREMENTS R-47); only the value `1` allows it.
pub const NETWORK_VARIABLE: &str = "RUNVIL_GATEWAY_TEST_NETWORK";

/// How a Gateway is started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    /// Output collected, in the test runner's job.
    Collected,
    /// As Workshop does, but staying in the test runner's job.
    Detached,
    /// With Workshop's exact flags, breaking away from the job.
    WorkshopExact,
}

impl<'home> GatewayCommand<'home> {
    /// A command with no arguments and the test environment of
    /// [`gateway_environment`].
    #[must_use]
    pub fn new(home: &'home TestHome) -> Self {
        Self {
            home,
            args: Vec::new(),
            overrides: Vec::new(),
            check_places: true,
            first_run: false,
            real_network: false,
            style: Style::Collected,
        }
    }

    /// Adds a command-line argument.
    #[must_use]
    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    /// Sets an environment variable for the Gateway only (never for the
    /// test process).
    #[must_use]
    pub fn env(mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.overrides
            .push((name.as_ref().to_owned(), value.as_ref().to_owned()));
        self
    }

    /// Starts the Gateway even when a folder it would use is outside the test
    /// folder. Only the safeguard's own tests use this, to see the Gateway
    /// refuse such folders itself (R-41.5).
    #[must_use]
    pub fn skip_place_check_for_safeguard_test(mut self) -> Self {
        self.check_places = false;
        self
    }

    /// Leaves a missing settings file missing, so the Gateway writes its own
    /// first-run file. Allowed only when it can find no model server program
    /// (no `RUNVIL_LLAMA_SERVER`, GitHub at [`crate::NO_GITHUB`]): the
    /// first-run profile's model is on the real Hugging Face, and without a
    /// program every load fails before anything is downloaded (S-1.4).
    #[must_use]
    pub fn first_run(mut self) -> Self {
        self.first_run = true;
        self
    }

    /// Lets the Gateway reach the real GitHub and Hugging Face, for the real
    /// suite's network tests (R-47): it gets no `RUNVIL_GITHUB_API_URL`, and
    /// its settings file may name any Hugging Face address or none. Every
    /// folder is still checked, and the test build's safeguard still runs.
    /// Nothing is started unless the test runner has
    /// [`NETWORK_VARIABLE`]` = 1`, nor with
    /// [`GatewayCommand::skip_place_check_for_safeguard_test`].
    #[must_use]
    pub fn real_network(mut self) -> Self {
        self.real_network = true;
        self
    }

    /// Starts the Gateway as Workshop does (C-3.2): no output streams (its
    /// standard input, output and error sent to the null device) and, on
    /// Windows, detached in a new process group. Unlike Workshop it stays
    /// in the test runner's job object, so a test runner that kills a
    /// timed-out test also ends the Gateway. Its output then reaches only
    /// `gateway.log`; [`Finished`] has none.
    #[must_use]
    pub fn like_workshop(mut self) -> Self {
        self.style = Style::Detached;
        self
    }

    /// As [`GatewayCommand::like_workshop`], with Workshop's exact Windows
    /// flags: it also asks to break away from the test runner's job object,
    /// and tries again without when that is refused. Only for the test that
    /// checks such a launch works; it must stop the Gateway by its handle.
    #[must_use]
    pub fn with_workshops_exact_flags(mut self) -> Self {
        self.style = Style::WorkshopExact;
        self
    }

    /// The whole environment the Gateway gets.
    #[must_use]
    pub fn environment(&self) -> Vec<(OsString, OsString)> {
        let mut vars = gateway_environment(self.home);
        if self.real_network {
            vars.retain(|(key, _)| !key.eq_ignore_ascii_case("RUNVIL_GITHUB_API_URL"));
        }
        for (name, value) in &self.overrides {
            let same = |key: &OsString| {
                if cfg!(windows) {
                    key.eq_ignore_ascii_case(name)
                } else {
                    key == name
                }
            };
            vars.retain(|(key, _)| !same(key));
            vars.push((name.clone(), value.clone()));
        }
        vars
    }

    /// The process to start, after the place check.
    fn command(&self) -> Result<Command, HarnessError> {
        let vars = self.environment();
        if self.real_network && !self.check_places {
            return Err(HarnessError::NetworkWithoutPlaceCheck);
        }
        if self.real_network {
            if std::env::var_os(NETWORK_VARIABLE).as_deref() != Some(OsStr::new("1")) {
                return Err(HarnessError::NetworkNotAllowed);
            }
        } else {
            check_github(&vars)?;
        }
        if self.check_places {
            let places = gateway_places(&vars);
            check_inside(self.home.root(), &places)?;
            let place = |name: &str| {
                places
                    .iter()
                    .find(|place| place.name == name)
                    .map_or_else(std::path::PathBuf::new, |place| place.path.clone())
            };
            let (settings, llama_dir) = (place("settings file"), place("llama.cpp folder"));
            crate::settings::prepare(&crate::settings::Start {
                settings: &settings,
                llama_dir: &llama_dir,
                first_run: self.first_run,
                real_network: self.real_network,
                vars: &vars,
                path_chosen: self
                    .overrides
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case("PATH")),
            })?;
        }
        let mut command = Command::new(gateway_exe()?);
        command
            .env_clear()
            .envs(vars)
            .args(&self.args)
            .current_dir(self.home.root());
        Ok(command)
    }

    /// Starts the Gateway and waits for it to exit, stopping it if it is
    /// still running after `timeout`.
    ///
    /// # Errors
    ///
    /// When a place is outside the test folder (nothing is started), the
    /// executable is unusable, it cannot be started, or it timed out.
    pub fn run(self, timeout: Duration) -> Result<Finished, HarnessError> {
        RunningGateway::start(self.command()?, self.style)?.wait(timeout)
    }

    /// Starts the Gateway and leaves it running.
    ///
    /// # Errors
    ///
    /// When a place is outside the test folder (nothing is started), the
    /// executable is unusable, or it cannot be started.
    pub fn spawn(self) -> Result<RunningGateway, HarnessError> {
        RunningGateway::start(self.command()?, self.style)
    }
}

/// Refuses an environment whose `RUNVIL_GITHUB_API_URL` is missing, empty
/// or off this computer, so a test Gateway can never reach the real GitHub
/// (S-13.8, S-13.41).
fn check_github(vars: &[(OsString, OsString)]) -> Result<(), HarnessError> {
    let api = vars
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("RUNVIL_GITHUB_API_URL"))
        .map(|(_, value)| value.to_string_lossy().into_owned());
    match api {
        Some(api) if github_is_local(&api) => Ok(()),
        other => Err(HarnessError::GithubOffThisComputer(
            other.unwrap_or_default(),
        )),
    }
}

/// How long, after the process exits, its output is still waited for: a
/// process it started may hold the pipes open for much longer.
const OUTPUT_GRACE: Duration = Duration::from_secs(2);

/// How long stopping waits for the process to be gone.
const STOP_DEADLINE: Duration = Duration::from_secs(10);

/// A Gateway the harness started. Dropping it stops the process by its
/// handle if it is still running.
#[derive(Debug)]
pub struct RunningGateway {
    child: Child,
    stdout: Collector,
    stderr: Collector,
}

/// Output read on its own thread, so a full pipe never blocks the process
/// and waiting never depends on the pipe being closed.
#[derive(Debug, Clone, Default)]
struct Collector {
    bytes: Arc<Mutex<Vec<u8>>>,
    done: Arc<AtomicBool>,
}

impl Collector {
    fn start(stream: Option<impl Read + Send + 'static>) -> Self {
        let collector = Self::default();
        let Some(mut stream) = stream else {
            collector.done.store(true, Ordering::Release);
            return collector;
        };
        let shared = collector.clone();
        thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            while let Ok(read) = stream.read(&mut chunk) {
                if read == 0 {
                    break;
                }
                lock(&shared.bytes).extend_from_slice(&chunk[..read]);
            }
            shared.done.store(true, Ordering::Release);
        });
        collector
    }

    /// What was read, waiting until `deadline` at most for the stream to
    /// end.
    fn text(&self, deadline: Instant) -> String {
        while !self.done.load(Ordering::Acquire) && Instant::now() < deadline {
            thread::sleep(POLL);
        }
        String::from_utf8_lossy(&lock(&self.bytes)).into_owned()
    }
}

/// Locks `bytes`, also after a reader thread panicked.
fn lock(bytes: &Mutex<Vec<u8>>) -> MutexGuard<'_, Vec<u8>> {
    bytes.lock().unwrap_or_else(PoisonError::into_inner)
}

impl RunningGateway {
    /// Starts `command` in `style`.
    fn start(mut command: Command, style: Style) -> Result<Self, HarnessError> {
        command.stdin(Stdio::null());
        let spawned = if style == Style::Collected {
            command.stdout(Stdio::piped()).stderr(Stdio::piped());
            command.spawn()
        } else {
            command.stdout(Stdio::null()).stderr(Stdio::null());
            spawn_detached(&mut command, style == Style::WorkshopExact)
        };
        let mut child = spawned.map_err(|source| HarnessError::Io {
            action: "start",
            path: command.get_program().into(),
            source,
        })?;
        let stdout = Collector::start(child.stdout.take());
        let stderr = Collector::start(child.stderr.take());
        Ok(Self {
            child,
            stdout,
            stderr,
        })
    }

    /// The process id.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Waits for the process to exit, stopping it if it is still running
    /// after `timeout`. Its output is what it wrote by then, waited for at
    /// most a moment after it exits.
    ///
    /// # Errors
    ///
    /// [`HarnessError::Timeout`] when it had to be stopped, or a failure to
    /// look at the process.
    pub fn wait(mut self, timeout: Duration) -> Result<Finished, HarnessError> {
        let deadline = Instant::now() + timeout;
        loop {
            let status = self.child.try_wait().map_err(|source| HarnessError::Io {
                action: "wait for",
                path: "runvil-gateway".into(),
                source,
            })?;
            if let Some(status) = status {
                let output_deadline = Instant::now() + OUTPUT_GRACE;
                return Ok(Finished {
                    status,
                    stdout: self.stdout.text(output_deadline),
                    stderr: self.stderr.text(output_deadline),
                });
            }
            if Instant::now() >= deadline {
                self.stop();
                return Err(HarnessError::Timeout(timeout));
            }
            thread::sleep(POLL);
        }
    }

    /// Whether the process is still running.
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Stops the process by its handle (as killing it in Task Manager
    /// does), waits by that handle until it has exited, and returns what it
    /// wrote.
    ///
    /// # Errors
    ///
    /// When the process cannot be looked at, or has not exited within
    /// 10 seconds after being stopped.
    pub fn kill(mut self) -> Result<Finished, HarnessError> {
        self.stop();
        self.wait(STOP_DEADLINE)
    }

    /// Stops the process by its handle and waits, for [`STOP_DEADLINE`] at
    /// most, for it to be gone.
    fn stop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(None)) {
            return;
        }
        let _ = self.child.kill();
        let deadline = Instant::now() + STOP_DEADLINE;
        while matches!(self.child.try_wait(), Ok(None)) {
            if Instant::now() >= deadline {
                eprintln!(
                    "process {} did not stop within {STOP_DEADLINE:?}",
                    self.child.id()
                );
                return;
            }
            thread::sleep(POLL);
        }
    }
}

impl Drop for RunningGateway {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Windows: a new process group (C-3.2).
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
/// Windows: no console (C-3.2).
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
/// Windows: outside the starting process's job object, where allowed
/// (C-3.2).
#[cfg(windows)]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

/// Spawns `command` detached as Workshop does (C-3.2): on Windows in a new
/// process group with no console, elsewhere in its own process group. With
/// `breakaway`, on Windows it first asks to break away from the job object
/// too, and tries again without when that is refused (a job that forbids
/// breakaway refuses with "access denied"), exactly as Workshop does.
fn spawn_detached(command: &mut Command, breakaway: bool) -> std::io::Result<Child> {
    #[cfg(not(windows))]
    let _ = breakaway;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        let detached = CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS;
        if !breakaway {
            return command.creation_flags(detached).spawn();
        }
        match command
            .creation_flags(detached | CREATE_BREAKAWAY_FROM_JOB)
            .spawn()
        {
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                command.creation_flags(detached).spawn()
            }
            result => result,
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0).spawn()
    }
    #[cfg(not(any(windows, unix)))]
    {
        command.spawn()
    }
}

/// Starts `command` and waits for it to exit, stopping it by its handle if
/// it is still running after `timeout`. The harness uses it for the Gateway;
/// its own tests use it for helper programs.
///
/// # Errors
///
/// When the program cannot be started, or did not finish in time.
pub fn run_program(command: Command, timeout: Duration) -> Result<Finished, HarnessError> {
    RunningGateway::start(command, Style::Collected)?.wait(timeout)
}
