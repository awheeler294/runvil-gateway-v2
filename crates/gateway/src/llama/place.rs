//! Trying a new build, putting it in place safely and repairing an
//! interrupted install (S-13.13, S-13.14, S-13.15).

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use super::find::PROGRAM;
use super::record;

/// How long a new build's `--version` may take (S-13.13).
pub(crate) const VERSION_LIMIT: Duration = Duration::from_secs(60);

/// How many times a rename or removal is tried again while the system
/// answers "access denied" or "in use" (S-13.14).
const RETRIES: u32 = 8;

/// The pause between those tries: 8 of them make about 6 seconds.
const RETRY_PAUSE: Duration = Duration::from_millis(750);

/// How long the output of a finished `--version` is still waited for.
const OUTPUT_GRACE: Duration = Duration::from_secs(5);

/// How often a running `--version` is looked at.
const POLL: Duration = Duration::from_millis(25);

/// The install folder and its working folders (S-13.2).
#[derive(Debug, Clone)]
pub(crate) struct Folders {
    /// `llama.cpp`, the install.
    pub(crate) install: PathBuf,
    /// `llama.cpp.download`.
    pub(crate) download: PathBuf,
    /// `llama.cpp.staging`.
    pub(crate) staging: PathBuf,
    /// `llama.cpp.rollback`.
    pub(crate) rollback: PathBuf,
}

/// The shallowest `llama-server` program under `folder`, searched breadth
/// first with folders in name order (S-13.13).
pub(crate) fn program_in(folder: &Path) -> Option<PathBuf> {
    let mut queue = VecDeque::from([folder.to_path_buf()]);
    while let Some(current) = queue.pop_front() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(fs::DirEntry::file_name);
        let mut folders = Vec::new();
        for entry in entries {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() && entry.file_name() == PROGRAM {
                return Some(entry.path());
            }
        }
        queue.extend(folders);
    }
    None
}

/// Runs `program --version`, allowed `limit`; `Ok` when it ends
/// successfully in time (S-13.13).
pub(crate) fn try_version(program: &Path, limit: Duration) -> Result<(), String> {
    let failed = |status: &str, output: &str| {
        format!("the new llama-server failed to start ({status}): {output}")
    };
    let mut command = Command::new(program);
    command.arg("--version");
    match run_with_limit(command, limit, OUTPUT_GRACE) {
        Ok((status, _)) if status.success() => Ok(()),
        Ok((status, output)) => Err(failed(&status.to_string(), &output)),
        Err((reason, output)) => Err(failed(&reason, &output)),
    }
}

/// Runs `command` with no input and its output collected, allowed `limit`,
/// then stopped by its handle. Its output is waited for at most `grace`
/// after it ends, since a process it started may hold the pipes open.
/// Returns how it ended and its output (standard output, then standard
/// error, trimmed), or why it did not end and its output so far.
pub(crate) fn run_with_limit(
    mut command: Command,
    limit: Duration,
    grace: Duration,
) -> Result<(ExitStatus, String), (String, String)> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| (error.to_string(), String::new()))?;
    let readers = [
        child.stdout.take().map(collect),
        child.stderr.take().map(collect),
    ];
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if started.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(format!("no answer within {} s", limit.as_secs()));
            }
            Ok(None) => thread::sleep(POLL),
            Err(error) => break Err(error.to_string()),
        }
    };
    let deadline = Instant::now() + grace;
    let output: Vec<String> = readers
        .into_iter()
        .flatten()
        .filter_map(|reader| {
            reader
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .ok()
        })
        .collect();
    let output = output.join("\n").trim().to_owned();
    match status {
        Ok(status) => Ok((status, output)),
        Err(reason) => Err((reason, output)),
    }
}

/// Reads all of `stream` on a thread of its own, as lossy text, sent when
/// the stream ends.
fn collect(mut stream: impl io::Read + Send + 'static) -> mpsc::Receiver<String> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        let _ = send.send(String::from_utf8_lossy(&bytes).into_owned());
    });
    receive
}

/// Starts a console program without a window of its own: the Gateway may
/// have no console (C-3.2).
#[cfg(windows)]
fn no_window(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Other systems open no windows.
#[cfg(not(windows))]
fn no_window(_: &mut Command) {}

/// Puts the tried build in `folders.staging` in place (S-13.14): an old
/// rollback folder is removed, the current install moved aside to it, the
/// staging folder renamed to the install, then the rollback folder removed.
/// If the second rename fails the old install is put back.
pub(crate) fn put_in_place(folders: &Folders) -> Result<(), String> {
    if folders.rollback.exists() {
        retried(|| fs::remove_dir_all(&folders.rollback)).map_err(|error| {
            format!(
                "moving the old build aside ({error}); is a llama-server from it still running?"
            )
        })?;
    }
    let had_install = folders.install.exists();
    if had_install {
        retried(|| fs::rename(&folders.install, &folders.rollback)).map_err(|error| {
            format!(
                "moving the old build aside ({error}); is a llama-server from it still running?"
            )
        })?;
    }
    if let Err(error) = retried(|| fs::rename(&folders.staging, &folders.install)) {
        if had_install
            && let Err(back) = retried(|| fs::rename(&folders.rollback, &folders.install))
        {
            tracing::error!(
                "cannot put the old llama.cpp build back from {} ({back})",
                folders.rollback.display()
            );
        }
        return Err(format!(
            "putting the new build in place at {} ({error})",
            folders.install.display()
        ));
    }
    if had_install && let Err(error) = retried(|| fs::remove_dir_all(&folders.rollback)) {
        tracing::warn!(
            "cannot remove the old llama.cpp build at {} ({error})",
            folders.rollback.display()
        );
    }
    Ok(())
}

/// What the repair of an interrupted install did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Repair {
    /// Nothing needed doing.
    Nothing,
    /// The rollback folder was renamed back to the install.
    Restored,
    /// It should have been, but the rename failed: why.
    Failed(String),
}

/// When the install folder is missing but the rollback folder holds an
/// install record, renames the rollback folder back (S-13.15).
pub(crate) fn repair(folders: &Folders) -> Repair {
    if folders.install.exists() || record::read(&folders.rollback).is_none() {
        return Repair::Nothing;
    }
    match retried(|| fs::rename(&folders.rollback, &folders.install)) {
        Ok(()) => Repair::Restored,
        Err(error) => Repair::Failed(error.to_string()),
    }
}

/// Runs `step`, trying again up to [`RETRIES`] times while the system
/// answers "access denied" or "in use".
pub(crate) fn retried(step: impl Fn() -> io::Result<()>) -> io::Result<()> {
    retried_with(step, RETRY_PAUSE)
}

/// [`retried`] with `pause` between tries.
fn retried_with(step: impl Fn() -> io::Result<()>, pause: Duration) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match step() {
            Err(error) if tries < RETRIES && busy(&error) => {
                tries += 1;
                thread::sleep(pause);
            }
            other => return other,
        }
    }
}

/// Whether `error` is "access denied" or "in use", which an antivirus or
/// Windows still releasing a program can cause for a moment.
fn busy(error: &io::Error) -> bool {
    // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION.
    error.kind() == io::ErrorKind::PermissionDenied
        || (cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33)))
}

#[cfg(test)]
#[path = "place-tests.rs"]
mod tests;
