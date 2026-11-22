//! Asking pip and npm where their caches are (S-19.48): `pip cache dir`
//! and `npm config get cache`, only when the program is found on `PATH`,
//! each allowed [`LIMIT`]. It runs in a job of its own with everything it
//! starts (a `.cmd` file's `cmd.exe` and the `node` or `python` behind
//! it), all ended by the job's handle when it runs out of time or ends; it
//! runs in a judged local folder (the temporary folder), never the
//! Gateway's working folder; only the first 64 KiB of its standard output
//! is read. A program that does not answer, or answers something that is
//! not an absolute folder path, leaves its row as S-19.33 places it.
//!
//! `PATH`'s folders are judged before any is looked in: only absolute
//! folders on this computer's own drives (S-2.18, by Windows' table of
//! drives, never touching another computer's), never another app's private
//! folder (S-2.19), links on the way judged by their stored targets first.
//! Test builds ask only a program inside the temporary folder, so no test
//! ever runs the real pip or npm; unit tests use a stand-in ([`Ask`]).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use crate::library::browse::drives::{Place, Table, place_of};
use crate::library::disk::links::followable_where;
use crate::llama::place::{Bounds, run_bounded};
use crate::settings::protected::{is_at_or_inside, is_private};

/// How long each program is given to answer (PLAN-22.md question 9).
pub(crate) const LIMIT: Duration = Duration::from_secs(5);

/// How long its output is waited for after it ends.
const GRACE: Duration = Duration::from_secs(1);

/// The most bytes of an answer read.
const MOST: u64 = 64 * 1024;

/// The two programs asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Program {
    /// `pip cache dir`.
    Pip,
    /// `npm config get cache`.
    Npm,
}

impl Program {
    /// The program's name, without an extension.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Pip => "pip",
            Self::Npm => "npm",
        }
    }

    /// The question asked.
    pub(crate) const fn args(self) -> &'static [&'static str] {
        match self {
            Self::Pip => &["cache", "dir"],
            Self::Npm => &["config", "get", "cache"],
        }
    }
}

/// What asks a program its question: its output when it answered, else
/// `None`.
pub(crate) type Ask = Arc<dyn Fn(Program) -> Option<String> + Send + Sync>;

/// The folders the two programs named.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Asked {
    /// pip's cache folder.
    pub(crate) pip: Option<PathBuf>,
    /// npm's cache folder (`<base>`).
    pub(crate) npm: Option<PathBuf>,
}

/// An asker that never asks: no program is run.
pub(crate) fn nobody() -> Ask {
    Arc::new(|_| None)
}

/// Both programs asked through `ask`, pip on a thread of its own, each
/// answer read as a folder ([`folder`]).
pub(crate) fn both(ask: &Ask) -> Asked {
    let pip_ask = Arc::clone(ask);
    let pip = std::thread::Builder::new()
        .name("pip cache dir".to_owned())
        .spawn(move || pip_ask(Program::Pip));
    let npm = ask(Program::Npm);
    let pip = match pip {
        Ok(thread) => thread.join().ok().flatten(),
        Err(_) => ask(Program::Pip),
    };
    Asked {
        pip: pip.as_deref().and_then(folder),
        npm: npm.as_deref().and_then(folder),
    }
}

/// The folder an answer names: its first line without surrounding spaces,
/// when that is an absolute path.
pub(crate) fn folder(answer: &str) -> Option<PathBuf> {
    let line = answer.lines().next()?.trim();
    let path = PathBuf::from(line);
    (!line.is_empty() && path.is_absolute()).then_some(path)
}

/// The file names `program` may have: on Windows `<name>.exe`, `.cmd` and
/// `.bat`, in that order; elsewhere `<name>`.
fn file_names(program: Program) -> Vec<String> {
    if cfg!(windows) {
        ["exe", "cmd", "bat"]
            .iter()
            .map(|extension| format!("{}.{extension}", program.name()))
            .collect()
    } else {
        vec![program.name().to_owned()]
    }
}

/// `program` in the first of `path`'s folders that has it; each folder
/// judged first: absolute, not another app's private folder, on this
/// computer's own drives (`local`), links on the way judged by their
/// stored targets. Nothing is run.
pub(crate) fn find(
    program: Program,
    path: Option<&OsStr>,
    local: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let names = file_names(program);
    path.into_iter()
        .flat_map(std::env::split_paths)
        .filter(|folder| {
            folder.is_absolute()
                && !is_private(folder)
                && local(folder)
                && followable_where(folder, local)
        })
        .flat_map(|folder| {
            names
                .iter()
                .map(|name| folder.join(name))
                .collect::<Vec<_>>()
        })
        .find(|candidate| followable_where(candidate, local) && candidate.is_file())
}

/// Runs `program` with `which`'s question, allowed [`LIMIT`] then stopped
/// by its handle; its output when it ended well.
fn run(program: &Path, which: Program, dir: &Path) -> Option<String> {
    let mut command = Command::new(program);
    command.args(which.args()).current_dir(dir);
    let bounds = Bounds {
        limit: LIMIT,
        grace: GRACE,
        most: MOST,
        stdout_only: true,
        tree: true,
    };
    match run_bounded(command, bounds) {
        Ok((status, output)) if status.success() => Some(output),
        Ok(_) | Err(_) => None,
    }
}

/// The real asker: each program looked for on `path` (`PATH`) with the
/// drives of `drives`, then run. Test builds run only a program inside the
/// temporary folder.
pub(crate) fn system(path: Option<OsString>, drives: Arc<dyn Table>, dir: PathBuf) -> Ask {
    Arc::new(move |which| {
        let local = |place: &Path| place_of(drives.as_ref(), place) == Place::Local;
        let program = find(which, path.as_deref(), &local)?;
        if cfg!(debug_assertions) && !may_run(&program, &std::env::temp_dir()) {
            return None;
        }
        // The folder it runs in is judged like any other place first.
        let usable = dir.is_absolute()
            && !is_private(&dir)
            && local(&dir)
            && followable_where(&dir, &local)
            && dir.is_dir();
        if !usable {
            return None;
        }
        run(&program, which, &dir)
    })
}

/// Whether a test build may run `program`: only inside the temporary
/// folder `temp`, never in another app's private folder.
fn may_run(program: &Path, temp: &Path) -> bool {
    is_at_or_inside(program, temp) && !is_private(program)
}

#[cfg(test)]
#[path = "ask-tests.rs"]
mod tests;
