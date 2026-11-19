//! `cargo xtask harness-tests`: the Harness client's own tests, run
//! unchanged at the pinned commit (COMPATIBILITY C-17.1, layer 1; PLAN.md,
//! milestone 3.2).
//!
//! They run only in a `runvil-harness` checkout. So this makes a temporary
//! folder (after checking at least 5 GiB are free there), fetches exactly
//! the pinned commit into it (a shallow fetch of that one commit), runs
//! `cargo test -p harness-gateway-client --locked` there with its own
//! `CARGO_TARGET_DIR` and `CARGO_HOME` inside the folder (so every crate it
//! downloads lands there, not in the user's own Cargo folder), then deletes
//! the folder and checks it is gone. Folders an interrupted run left behind
//! (`rgw-harness-tests-<pid>` whose process is no longer running) are
//! deleted first. It is not one of the checks before a push: it compiles
//! much of Runvil.
//!
//! The tests are built with this workspace's pinned toolchain
//! (`RUSTUP_TOOLCHAIN`, from `rust-toolchain.toml`), not the checkout's own
//! pin, so that running them installs no other toolchain.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The Harness client's repository.
pub(crate) const REPOSITORY: &str = "https://github.com/cppalliance/runvil-harness";

/// The pinned commit: Workshop's pin (PLAN.md).
pub(crate) const PIN: &str = "1664eaf363569d629d8ec65f3e0381bded3449bd";

/// The free space the temporary folder needs (CLAUDE.md: test downloads
/// only with at least 5 GB free).
pub(crate) const NEEDED_FREE: u64 = 5 * 1024 * 1024 * 1024;

/// Environment variables that would change the build in the checkout:
/// this workspace's own settings and flags.
const CLEARED: &[&str] = &[
    "CARGO_TARGET_DIR",
    "CARGO_BUILD_WARNINGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "RUSTC_WRAPPER",
    "CARGO_BUILD_TARGET_DIR",
];

/// The start of the temporary folder's name; the process id follows.
const PREFIX: &str = "rgw-harness-tests-";

/// Runs the Harness client's own tests; `root` is this workspace. Returns
/// a line saying they passed and the folder is gone, or what went wrong.
pub(crate) fn run(root: &Path) -> Result<String, String> {
    let temp = std::env::temp_dir();
    for left in remove_stale(&temp, pid_running)? {
        println!("deleted {}, left by an interrupted run", left.display());
    }
    let free = free_space(&temp)?;
    enough_space(free)?;
    let toolchain = toolchain(
        &fs::read_to_string(root.join("rust-toolchain.toml")).map_err(|error| {
            format!("cannot read this workspace's rust-toolchain.toml: {error}")
        })?,
    )?;
    let folder = temp.join(format!("{PREFIX}{}", std::process::id()));
    if folder.exists() {
        return Err(format!("{} is already there", folder.display()));
    }
    fs::create_dir(&folder)
        .map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    let outcome = in_folder(&folder, &toolchain);
    let removed = remove(&folder);
    match (outcome, removed) {
        (Ok(downloaded), Ok(())) => Ok(format!(
            "the Harness client's own tests passed at {PIN}; {:.0} MiB were downloaded into its own CARGO_HOME; {} was deleted",
            gib(downloaded) * 1024.0,
            folder.display()
        )),
        (Err(problem), Ok(())) => Err(format!("{problem}; {} was deleted", folder.display())),
        (Ok(_), Err(problem)) => Err(format!("the tests passed, but {problem}")),
        (Err(problem), Err(left)) => Err(format!("{problem}; also {left}")),
    }
}

/// The fetch, the check of the commit and the tests, in `folder`; the
/// bytes Cargo downloaded into its own `CARGO_HOME` there.
fn in_folder(folder: &Path, toolchain: &str) -> Result<u64, String> {
    let checkout = folder.join("runvil-harness");
    let git = |args: &[&str]| {
        let mut command = Command::new("git");
        command.arg("-C").arg(&checkout).args(args);
        command.env("GIT_TERMINAL_PROMPT", "0");
        command
    };
    fs::create_dir(&checkout)
        .map_err(|error| format!("cannot create {}: {error}", checkout.display()))?;
    succeed(git(&["init", "--quiet"]), "git init")?;
    succeed(
        git(&["fetch", "--depth", "1", "--no-tags", REPOSITORY, PIN]),
        "git fetch of the pinned commit",
    )?;
    succeed(
        git(&[
            "-c",
            "advice.detachedHead=false",
            "checkout",
            "--quiet",
            "FETCH_HEAD",
        ]),
        "git checkout of the pinned commit",
    )?;
    let head = git(&["rev-parse", "HEAD"])
        .output()
        .map_err(|error| format!("cannot run git rev-parse: {error}"))?;
    let head = String::from_utf8_lossy(&head.stdout).trim().to_owned();
    if head != PIN {
        return Err(format!("the checkout is at {head:?}, not {PIN}"));
    }
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(&checkout)
        .args(["test", "-p", "harness-gateway-client", "--locked"]);
    for name in CLEARED {
        cargo.env_remove(name);
    }
    cargo
        .env("CARGO_TARGET_DIR", folder.join("target"))
        .env("CARGO_HOME", folder.join("cargo-home"))
        .env("RUSTUP_TOOLCHAIN", toolchain);
    succeed(cargo, "cargo test -p harness-gateway-client --locked")?;
    Ok(size(&folder.join("cargo-home")))
}

/// The bytes of the files under `folder`, links not followed.
fn size(folder: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![folder.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(meta) = fs::symlink_metadata(&current) else {
            continue;
        };
        if meta.is_dir() {
            if let Ok(entries) = fs::read_dir(&current) {
                stack.extend(entries.filter_map(Result::ok).map(|entry| entry.path()));
            }
        } else {
            total += meta.len();
        }
    }
    total
}

/// Deletes the folders `<temp>/rgw-harness-tests-<pid>` whose process is
/// not running (`running` says so; an unknown answer leaves the folder),
/// other than this process's own; the folders deleted.
pub(crate) fn remove_stale(
    temp: &Path,
    running: impl Fn(u32) -> Option<bool>,
) -> Result<Vec<PathBuf>, String> {
    let Ok(entries) = fs::read_dir(temp) else {
        return Ok(Vec::new());
    };
    let mut removed = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|name| name.strip_prefix(PREFIX))
            .filter(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if !is_folder || pid == std::process::id() || running(pid) != Some(false) {
            continue;
        }
        remove(&entry.path())?;
        removed.push(entry.path());
    }
    Ok(removed)
}

/// Whether a process with id `pid` is running; `None` when it cannot be
/// told.
#[cfg(windows)]
fn pid_running(pid: u32) -> Option<bool> {
    let filter = format!("PID eq {pid}");
    let output = Command::new("tasklist")
        .args(["/FI", &filter, "/FO", "CSV", "/NH"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let quoted = format!("\",\"{pid}\",");
    Some(String::from_utf8_lossy(&output.stdout).contains(&quoted))
}

/// Whether a process with id `pid` is running; `None` when it cannot be
/// told.
#[cfg(not(windows))]
fn pid_running(pid: u32) -> Option<bool> {
    let status = Command::new("ps")
        .args(["-p", &pid.to_string()])
        .output()
        .ok()?;
    Some(status.status.success())
}

/// Runs `command` with its output shown; an error naming `what` unless it
/// ends successfully.
fn succeed(mut command: Command, what: &str) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|error| format!("cannot run {what}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} failed ({status})"))
    }
}

/// An error unless `free` bytes are at least [`NEEDED_FREE`].
pub(crate) fn enough_space(free: u64) -> Result<(), String> {
    if free >= NEEDED_FREE {
        Ok(())
    } else {
        Err(format!(
            "only {:.1} GiB free in the temporary folder; the Harness client's tests need at least {} GiB",
            gib(free),
            NEEDED_FREE / (1024 * 1024 * 1024)
        ))
    }
}

/// `bytes` in GiB, for messages.
#[expect(clippy::cast_precision_loss, reason = "a rounded size in a message")]
fn gib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0 * 1024.0)
}

/// The `channel` of a `rust-toolchain.toml` file's text.
pub(crate) fn toolchain(text: &str) -> Result<String, String> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("channel"))
        .filter_map(|rest| rest.trim_start().strip_prefix('='))
        .map(|value| value.trim().trim_matches('"').to_owned())
        .find(|value| !value.is_empty())
        .ok_or_else(|| "rust-toolchain.toml names no channel".to_owned())
}

/// The bytes free for this user on the disk holding `folder`.
#[cfg(windows)]
fn free_space(folder: &Path) -> Result<u64, String> {
    let text = folder.display().to_string().replace('\'', "''");
    let script = format!(
        "[System.IO.DriveInfo]::new([System.IO.Path]::GetPathRoot('{text}')).AvailableFreeSpace"
    );
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|error| format!("cannot ask PowerShell for the free space: {error}"))?;
    let answer = String::from_utf8_lossy(&output.stdout);
    answer
        .trim()
        .parse()
        .map_err(|_| format!("cannot read the free space from {:?}", answer.trim()))
}

/// The bytes free for this user on the disk holding `folder`.
#[cfg(not(windows))]
fn free_space(folder: &Path) -> Result<u64, String> {
    let output = Command::new("df")
        .arg("-Pk")
        .arg(folder)
        .output()
        .map_err(|error| format!("cannot run df: {error}"))?;
    df_free(&String::from_utf8_lossy(&output.stdout))
}

/// The available bytes in `df -Pk` output.
#[cfg_attr(
    all(windows, not(test)),
    expect(dead_code, reason = "Windows asks PowerShell")
)]
pub(crate) fn df_free(text: &str) -> Result<u64, String> {
    text.lines()
        .nth(1)
        .and_then(|line| line.split_whitespace().nth(3))
        .and_then(|kib| kib.parse::<u64>().ok())
        .map(|kib| kib * 1024)
        .ok_or_else(|| format!("cannot read the free space from df: {text:?}"))
}

/// Deletes `folder` and checks it is gone. Read-only files (git's packs on
/// Windows) are made writable first when a plain delete fails.
pub(crate) fn remove(folder: &Path) -> Result<(), String> {
    if fs::remove_dir_all(folder).is_err() {
        make_writable(folder);
        fs::remove_dir_all(folder)
            .map_err(|error| format!("cannot delete {}: {error}", folder.display()))?;
    }
    if folder.exists() {
        return Err(format!("{} is still there", folder.display()));
    }
    Ok(())
}

/// Clears the read-only mark of everything under `path`. Links (symbolic
/// links and Windows junctions) are left alone and never followed, so
/// nothing outside `path` is changed.
pub(crate) fn make_writable(path: &Path) {
    let mut stack: Vec<PathBuf> = vec![path.to_path_buf()];
    while let Some(current) = stack.pop() {
        if let Ok(meta) = fs::symlink_metadata(&current) {
            if meta.file_type().is_symlink() {
                continue;
            }
            let mut permissions = meta.permissions();
            if permissions.readonly() {
                #[expect(
                    clippy::permissions_set_readonly_false,
                    reason = "only to delete the temporary checkout"
                )]
                permissions.set_readonly(false);
                let _ = fs::set_permissions(&current, permissions);
            }
            if meta.is_dir()
                && let Ok(entries) = fs::read_dir(&current)
            {
                stack.extend(entries.filter_map(Result::ok).map(|entry| entry.path()));
            }
        }
    }
}

#[cfg(test)]
#[path = "harness-tests.rs"]
mod tests;
