//! NVIDIA's `nvidia-smi`: where the program is (S-12.3) and the two
//! questions the llama.cpp install asks it (S-13.5), each card's
//! generation and the driver's CUDA version. The card list of S-12.3
//! (feature 13) reuses the lookup.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::llama::place::run_with_limit;

/// The program's file name.
pub(crate) const PROGRAM: &str = if cfg!(windows) {
    "nvidia-smi.exe"
} else {
    "nvidia-smi"
};

/// The question for each card's generation (S-13.5).
pub(crate) const GENERATIONS: [&str; 2] = ["--query-gpu=compute_cap", "--format=csv,noheader"];

/// The exit code that means no card was found: an empty answer (S-12.3).
const NOTHING_FOUND: i32 = 6;

/// How long its output is waited for after it ends.
pub(crate) const OUTPUT_GRACE: Duration = Duration::from_secs(2);

/// What the lookup reads from the environment (S-12.3).
#[derive(Debug, Clone, Default)]
pub(crate) struct Places {
    /// `RUNVIL_NVIDIA_SMI`.
    pub(crate) variable: Option<OsString>,
    /// `PATH`.
    pub(crate) path: Option<OsString>,
    /// `ProgramFiles` (Windows).
    pub(crate) program_files: Option<OsString>,
    /// `SystemRoot` (Windows).
    pub(crate) system_root: Option<OsString>,
}

/// The program (S-12.3): `RUNVIL_NVIDIA_SMI` when set and not empty (even
/// when nothing is there, so a test's missing file runs nothing else);
/// else the program on `PATH`; else, on Windows,
/// `%ProgramFiles%\NVIDIA Corporation\NVSMI\nvidia-smi.exe`, then
/// `%SystemRoot%\System32\nvidia-smi.exe`.
pub(crate) fn program(places: &Places) -> Option<PathBuf> {
    program_on(places, cfg!(windows))
}

/// [`program`], with the Windows places looked in when `windows`.
pub(crate) fn program_on(places: &Places, windows: bool) -> Option<PathBuf> {
    if let Some(variable) = places.variable.as_ref().filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(variable));
    }
    let on_path = places
        .path
        .iter()
        .flat_map(std::env::split_paths)
        .filter(|folder| !folder.as_os_str().is_empty())
        .map(|folder| folder.join(PROGRAM))
        .find(|program| program.is_file());
    if on_path.is_some() || !windows {
        return on_path;
    }
    let set = |value: &Option<OsString>| {
        value
            .as_ref()
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let program_files = set(&places.program_files).map(|folder| {
        folder
            .join("NVIDIA Corporation")
            .join("NVSMI")
            .join(PROGRAM)
    });
    let system = set(&places.system_root).map(|folder| folder.join("System32").join(PROGRAM));
    [program_files, system]
        .into_iter()
        .flatten()
        .find(|program| program.is_file())
}

/// What `program` prints when run with `args`, allowed `limit`; exit code
/// 6 is an empty answer. `None` when it is missing, fails or runs too long.
pub(crate) fn ask(program: &Path, args: &[&str], limit: Duration) -> Option<String> {
    let mut command = Command::new(program);
    command.args(args);
    match run_with_limit(command, limit, OUTPUT_GRACE) {
        Ok((status, output)) if status.success() => Some(output),
        Ok((status, _)) if status.code() == Some(NOTHING_FOUND) => Some(String::new()),
        Ok(_) | Err(_) => None,
    }
}

/// Each card's generation from the answer to [`GENERATIONS`]: every line
/// that is a number such as `8.6`.
pub(crate) fn generations(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| {
            line.split_once('.').is_some_and(|(major, minor)| {
                [major, minor]
                    .iter()
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            })
        })
        .map(str::to_owned)
        .collect()
}

/// The driver's CUDA version from plain `nvidia-smi`'s answer: the first
/// `CUDA ... Version: X.Y` (S-13.5), as its two numbers.
pub(crate) fn cuda_version(output: &str) -> Option<(u32, u32)> {
    output.lines().find_map(|line| {
        let after_cuda = &line[line.find("CUDA")?..];
        let after = &after_cuda[after_cuda.find("Version:")? + "Version:".len()..];
        let number: String = after
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let (major, minor) = number.split_once('.')?;
        let minor = minor.split('.').next()?;
        Some((major.parse().ok()?, minor.parse().ok()?))
    })
}

#[cfg(test)]
#[path = "nvidia-tests.rs"]
mod tests;
