//! How Workshop finds the Gateway: the discovery file `gateway.json` (C-1.2,
//! C-1.3) and the instance lock `gateway.instance.lock` (C-3.3).
//!
//! The Gateway never takes `gateway.json.lock` (C-3.4): Workshop holds it
//! while it launches the Gateway.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::startup::places::Places;

mod live;

pub(crate) use live::{Live, live_elsewhere};

/// How many times renaming a new discovery file into place, or removing
/// it, is tried while Windows reports it as in use (a reader has it open).
const RENAME_TRIES: usize = 100;
/// The pause between those tries.
const RENAME_PAUSE: Duration = Duration::from_millis(10);

/// The Windows errors for a file in use: access denied and sharing
/// violation.
const IN_USE_ERRORS: [i32; 2] = [5, 32];

/// What the instance lock says about this launch.
#[derive(Debug)]
pub(crate) enum InstanceLock {
    /// This process holds the lock for as long as it keeps the file open.
    Held(File),
    /// Another process holds it (a normal answer, C-3.3).
    HeldElsewhere,
}

/// Takes the instance lock at `path` without waiting (C-3.3). The file is
/// created when missing and never truncated.
pub(crate) fn take_instance_lock(path: &Path) -> io::Result<InstanceLock> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(InstanceLock::Held(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(InstanceLock::HeldElsewhere),
        Err(fs::TryLockError::Error(error)) => Err(error),
    }
}

/// The contents of `gateway.json` (C-1.2), in the contract's field order.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Published {
    /// The port actually bound.
    pub(crate) port: u16,
    /// The bearer key.
    pub(crate) api_key: String,
    /// This process's id.
    pub(crate) pid: u32,
    /// The boot instant in Unix seconds.
    pub(crate) epoch: u64,
    /// The Gateway's version.
    pub(crate) version: String,
    /// The boot instant in RFC 3339.
    pub(crate) started_at: String,
}

impl fmt::Debug for Published {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Published")
            .field("port", &self.port)
            .field("api_key", &"<redacted>")
            .field("pid", &self.pid)
            .field("epoch", &self.epoch)
            .field("version", &self.version)
            .field("started_at", &self.started_at)
            .finish()
    }
}

/// Why the discovery file could not be written or removed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum DiscoveryError {
    /// The boot instant cannot be written as Unix seconds and RFC 3339.
    #[error("the boot time cannot be written: {0}")]
    Time(String),
    /// A file operation failed.
    #[error("cannot {action} {}", path.display())]
    Io {
        /// What was being done.
        action: &'static str,
        /// Where.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
}

impl Published {
    /// The file for a Gateway serving on `port` with `api_key`, as process
    /// `pid`, booted at `boot`.
    pub(crate) fn new(
        port: u16,
        api_key: &str,
        pid: u32,
        boot: SystemTime,
    ) -> Result<Self, DiscoveryError> {
        let epoch = boot
            .duration_since(UNIX_EPOCH)
            .map_err(|error| DiscoveryError::Time(error.to_string()))?
            .as_secs();
        let seconds =
            i64::try_from(epoch).map_err(|error| DiscoveryError::Time(error.to_string()))?;
        let started_at = time::OffsetDateTime::from_unix_timestamp(seconds)
            .map_err(|error| DiscoveryError::Time(error.to_string()))?
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|error| DiscoveryError::Time(error.to_string()))?;
        Ok(Self {
            port,
            api_key: api_key.to_owned(),
            pid,
            epoch,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            started_at,
        })
    }
}

/// Writes `gateway.json` so no reader ever sees half of it (C-1.3): a
/// uniquely named file beside it, synced, then renamed over it. A failed
/// write leaves the previous contents.
pub(crate) fn publish(places: &Places, published: &Published) -> Result<(), DiscoveryError> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let temp = places.discovery_temp(published.pid, COUNTER.fetch_add(1, Ordering::Relaxed));
    let io_error = |action, path: &Path| {
        let path = path.to_path_buf();
        move |source| DiscoveryError::Io {
            action,
            path,
            source,
        }
    };
    let mut bytes = serde_json::to_vec(published).map_err(|error| DiscoveryError::Io {
        action: "write",
        path: temp.clone(),
        source: io::Error::other(error),
    })?;
    bytes.push(b'\n');
    let written = write_new(&temp, &bytes).map_err(io_error("write", &temp));
    let renamed = written.and_then(|()| {
        rename_retrying(&temp, &places.discovery_file)
            .map_err(io_error("replace", &places.discovery_file))
    });
    if renamed.is_err() {
        let _ = fs::remove_file(&temp);
    }
    renamed
}

/// Writes `bytes` at `path` through [`write_replacing`], with a new file
/// beside it named after `path`, this process and a counter
/// (`<name>.<pid>-<n>.tmp`), so a stop half-way leaves the file as it was.
/// The download record and mark and the llama.cpp install record are saved
/// here (milestone 8.1); `gateway.json` through [`write_replacing`]; the
/// first-run settings file is written whole, then linked into place only
/// if no file is there.
pub(crate) fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    write_replacing(path, Path::new(&temp), bytes)
}

/// Writes `bytes` so no reader ever sees half of them, as `gateway.json`
/// is written: into `temp`, a new file beside `target`, synced, then
/// renamed over `target`, retrying while Windows says `target` is in use.
/// On failure `temp` is removed and `target` keeps what it held (the
/// download record and mark, WHAT-TO-STEAL-CHECK.md item 2).
pub(crate) fn write_replacing(target: &Path, temp: &Path, bytes: &[u8]) -> io::Result<()> {
    let written = write_new(temp, bytes).and_then(|()| rename_retrying(temp, target));
    if written.is_err() {
        let _ = fs::remove_file(temp);
    }
    written
}

/// Creates `path` (owner-only on Unix), writes `bytes` and syncs. A file
/// left there by a killed earlier process with the same id is removed
/// first, so it never blocks publishing and never keeps its own
/// permissions.
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Renames `from` over `to`, retrying while Windows says `to` is in use.
fn rename_retrying(from: &Path, to: &Path) -> io::Result<()> {
    retrying(|| fs::rename(from, to))
}

/// Runs `step`, again while Windows says a file it needs is in use (a
/// reader such as Workshop has it open), up to [`RENAME_TRIES`] times.
fn retrying(mut step: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match step() {
            Ok(()) => return Ok(()),
            Err(error)
                if tries < RENAME_TRIES
                    && error
                        .raw_os_error()
                        .is_some_and(|code| cfg!(windows) && IN_USE_ERRORS.contains(&code)) =>
            {
                tries += 1;
                std::thread::sleep(RENAME_PAUSE);
            }
            Err(error) => return Err(error),
        }
    }
}

/// Removes `gateway.json` only if its `pid` is `pid`, so a replacement's
/// file is never removed (C-1.3). Says whether it was removed.
pub(crate) fn withdraw(places: &Places, pid: u32) -> Result<bool, DiscoveryError> {
    let path = &places.discovery_file;
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(source) => {
            return Err(DiscoveryError::Io {
                action: "read",
                path: path.clone(),
                source,
            });
        }
    };
    let owner = serde_json::from_slice::<serde_json::Value>(&text)
        .ok()
        .and_then(|value| value.get("pid").and_then(serde_json::Value::as_u64));
    if owner != Some(u64::from(pid)) {
        return Ok(false);
    }
    match retrying(|| fs::remove_file(path)) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(DiscoveryError::Io {
            action: "remove",
            path: path.clone(),
            source,
        }),
    }
}

#[cfg(test)]
#[path = "discovery-tests.rs"]
mod tests;
