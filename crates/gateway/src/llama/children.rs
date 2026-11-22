//! The record of running model servers, `<home>/.runvil/run/
//! gateway.children.json` (S-1.14), and stopping the model servers an
//! earlier Gateway left behind (S-1.15).
//!
//! The file is a JSON object whose `model_servers` list holds one entry per
//! model server started and not yet stopped: the Gateway's process id and
//! start time, the model server's process id and start time (seconds since
//! the Unix epoch, 0 when unknown) and the program's path
//! (OVERNIGHT-DECISIONS.md 149). Every write goes to a sibling temporary
//! file renamed over the record (S-2.33); a missing or unreadable record
//! counts as empty, and failures to read or write it are ignored.
//!
//! A leftover is ended only when it is provably the process recorded: one
//! with that id is running, the recorded start time is not 0 and equals
//! its start time, and its program is the recorded one. It is checked and
//! ended through one handle ([`identity::Running`]), so its id cannot be
//! given to another process in between.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::identity::{self, Running};

/// The record's file name, in the run folder (C-1.1).
pub(crate) const RECORD_FILE: &str = "gateway.children.json";

/// How long leftovers that were ended get to exit (S-1.15).
const EXIT_WAIT: Duration = Duration::from_secs(5);

/// One model server in the record (S-1.14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    /// The process id of the Gateway that started it.
    pub(crate) gateway_pid: u32,
    /// That Gateway's start time.
    pub(crate) gateway_started: u64,
    /// The model server's process id.
    pub(crate) pid: u32,
    /// Its start time.
    pub(crate) started: u64,
    /// The program it runs.
    pub(crate) program: PathBuf,
}

impl Entry {
    /// The entry of `child`, running `program`, started by this Gateway.
    pub(crate) fn of(child: &Child, program: &Path) -> Self {
        let (gateway_pid, gateway_started) = identity::own();
        Self {
            gateway_pid,
            gateway_started,
            pid: child.id(),
            started: identity::started(child),
            program: program.to_owned(),
        }
    }
}

/// The file's shape.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    /// The entries.
    #[serde(default)]
    model_servers: Vec<Entry>,
}

/// The record; clones share it. One without a place keeps nothing.
#[derive(Debug, Clone, Default)]
pub(crate) struct Record(Arc<Inner>);

#[derive(Debug, Default)]
struct Inner {
    /// The file, if any.
    path: Option<PathBuf>,
    /// One change of the file at a time, holding the entries last read or
    /// written (none yet: `None`): the base of a change when the file
    /// cannot be read for a moment (OVERNIGHT-DECISIONS.md 159).
    lock: Mutex<Option<Vec<Entry>>>,
}

impl Record {
    /// The record in the run folder `run_dir`.
    pub(crate) fn in_folder(run_dir: &Path) -> Self {
        Self(Arc::new(Inner {
            path: Some(run_dir.join(RECORD_FILE)),
            lock: Mutex::new(None),
        }))
    }

    /// Adds `entry` (S-1.14).
    pub(crate) fn add(&self, entry: &Entry) {
        self.change(|entries| entries.push(entry.clone()));
    }

    /// Removes `entry`; nothing when it is not there.
    pub(crate) fn remove(&self, entry: &Entry) {
        self.change(|entries| entries.retain(|kept| kept != entry));
    }

    /// The entries now.
    #[cfg(test)]
    pub(crate) fn entries(&self) -> Vec<Entry> {
        self.0
            .path
            .as_deref()
            .and_then(|path| read(path).ok())
            .unwrap_or_default()
    }

    /// Reads the record, lets `change` change its entries and writes it.
    fn change(&self, change: impl FnOnce(&mut Vec<Entry>)) {
        let Some(path) = self.0.path.as_deref() else {
            return;
        };
        let mut known = self.0.lock.lock().unwrap_or_else(PoisonError::into_inner);
        // With nothing read or written yet, a change waits for the next one
        // rather than drop entries it cannot see.
        let Some(mut entries) = read(path).ok().or_else(|| known.clone()) else {
            return;
        };
        change(&mut entries);
        write(path, &entries);
        *known = Some(entries);
    }

    /// Start-up's stop of the model servers earlier Gateways left (S-1.15):
    /// an entry whose Gateway still runs and is not this one is kept; for
    /// every other entry the model server is ended if it is provably the
    /// one recorded, and the entry is dropped. A warning says how many were
    /// ended, and they get up to 5 seconds to exit. How many were ended.
    pub(crate) fn stop_leftovers(&self) -> usize {
        let own = identity::own();
        let mut ended: Vec<Running> = Vec::new();
        self.change(|entries| {
            entries.retain(|entry| {
                let keep = (entry.gateway_pid, entry.gateway_started) != own && gateway_runs(entry);
                if !keep && let Some(process) = provably(entry) {
                    process.end();
                    ended.push(process);
                }
                keep
            });
        });
        if ended.is_empty() {
            return 0;
        }
        tracing::warn!(
            "stopped {} model server(s) left running by an earlier Gateway",
            ended.len()
        );
        let deadline = Instant::now() + EXIT_WAIT;
        let stuck = ended
            .iter()
            .filter(|process| !process.wait_until(deadline))
            .count();
        if stuck > 0 {
            tracing::warn!(
                "{stuck} model server(s) left by an earlier Gateway did not exit within {} seconds",
                EXIT_WAIT.as_secs()
            );
        }
        ended.len()
    }
}

/// Whether the Gateway of `entry` is running: a process with its id and
/// the same start time exists.
fn gateway_runs(entry: &Entry) -> bool {
    Running::open(entry.gateway_pid, false)
        .is_some_and(|process| process.started() == entry.gateway_started)
}

/// The model server of `entry`, open to be ended, only when it is provably
/// the process recorded (S-1.15).
fn provably(entry: &Entry) -> Option<Running> {
    if entry.started == 0 {
        return None;
    }
    let process = Running::open(entry.pid, true)?;
    let same = process.started() == entry.started
        && process
            .program()
            .is_some_and(|program| same_program(&program, &entry.program));
    same.then_some(process)
}

/// Whether `a` and `b` are the same program: compared after resolving
/// both, or as written when either cannot be resolved (S-1.15).
pub(crate) fn same_program(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The entries of the record at `path`; none when it is missing or its
/// content cannot be read as a record. `Err` when the file is there but
/// cannot be opened or read just now (held by another program).
fn read(path: &Path) -> Result<Vec<Entry>, ()> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice::<Saved>(&bytes)
            .map_or_else(|_| Vec::new(), |saved| saved.model_servers)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err(()),
    }
}

/// Writes `entries` to the record at `path` through a sibling temporary
/// file renamed over it ([`crate::discovery::save`]); a failure leaves the
/// record as it was.
fn write(path: &Path, entries: &[Entry]) {
    let saved = Saved {
        model_servers: entries.to_vec(),
    };
    let Ok(mut bytes) = serde_json::to_vec_pretty(&saved) else {
        return;
    };
    bytes.push(b'\n');
    if let Some(folder) = path.parent() {
        let _ = fs::create_dir_all(folder);
    }
    // The shared safe write (WHAT-TO-STEAL-CHECK.md item 2); a failure is
    // ignored (S-1.14).
    let _ = crate::discovery::save(path, &bytes);
}

#[cfg(test)]
#[path = "children-tests.rs"]
mod tests;
