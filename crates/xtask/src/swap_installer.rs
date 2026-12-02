//! `cargo xtask swap-installer` (milestone 22.2): makes the one file the
//! owner tries, `target\swap\Swap-In-New-Gateway.exe`, with its
//! `.sha256` beside it. It builds the release Gateway and the release
//! swap installer, refuses a Gateway without the new Gateway's mark, and
//! adds the Gateway and its footer (format GW02, with the build date) to
//! the installer using the installer crate's own writer.

use std::path::{Path, PathBuf};
use std::process::Command;

use swap_installer::payload;
use time::OffsetDateTime;

/// The made file's name.
const NAME: &str = "Swap-In-New-Gateway.exe";

/// The installer with the Gateway and footer added, and the line for its
/// `.sha256` file (`<hex>  <file name>`).
#[derive(Debug)]
pub(crate) struct Made {
    /// The whole file.
    pub(crate) file: Vec<u8>,
    /// The `.sha256` file's text.
    pub(crate) sha256_line: String,
}

/// Makes the file from the installer's and the Gateway's bytes, made at
/// `now`.
///
/// # Errors
///
/// When the Gateway does not carry the new Gateway's mark.
fn make(
    installer: &[u8],
    gateway: &[u8],
    now: OffsetDateTime,
    file_name: &str,
) -> Result<Made, String> {
    check_mark(gateway)?;
    let file = payload::append(installer, gateway, now);
    let hex = hex(&payload::sha256(&file));
    Ok(Made {
        file,
        sha256_line: format!("{hex}  {file_name}\n"),
    })
}

/// Refuses a Gateway without the new Gateway's mark (also used by the share
/// kit).
///
/// # Errors
///
/// When the mark is missing.
pub(crate) fn check_mark(gateway: &[u8]) -> Result<(), String> {
    if payload::carries_mark(gateway) {
        Ok(())
    } else {
        Err(
            "the release Gateway does not carry the new Gateway's mark; nothing was made"
                .to_owned(),
        )
    }
}

/// Lower-case hex of `bytes`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Builds both release programs and writes the file and its checksum.
///
/// # Errors
///
/// A plain sentence when a build or a file step fails.
pub(crate) fn run(root: &Path) -> Result<String, String> {
    let (target, gateway) = release_gateway(root)?;
    build(root, &target, "swap-installer", "swap-installer")?;
    let installer = read(&target.join("release/swap-installer.exe"))?;
    let made = make(&installer, &gateway, OffsetDateTime::now_utc(), NAME)?;
    let exe = write_pair(&target.join("swap"), NAME, &made)?;
    Ok(format!(
        "made {} ({} bytes)\n{}",
        exe.display(),
        made.file.len(),
        made.sha256_line.trim_end()
    ))
}

/// Builds the release Gateway, checks its mark and returns the target folder
/// with the Gateway's bytes (used by `swap-installer` and `share-kit`).
///
/// # Errors
///
/// A plain sentence when the build fails, the file cannot be read or the
/// mark is missing.
pub(crate) fn release_gateway(root: &Path) -> Result<(PathBuf, Vec<u8>), String> {
    let target = target_dir(root, std::env::var_os("CARGO_TARGET_DIR"));
    build(root, &target, "gateway", "runvil-gateway")?;
    let gateway = read(&target.join("release/runvil-gateway.exe"))?;
    check_mark(&gateway)?;
    Ok((target, gateway))
}

/// Reads a file, with a plain error.
fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// Where cargo puts builds: `CARGO_TARGET_DIR` (a relative one is taken
/// from the repository root, as the build below is), else `target`.
pub(crate) fn target_dir(root: &Path, variable: Option<std::ffi::OsString>) -> PathBuf {
    variable.map_or_else(|| root.join("target"), |dir| root.join(dir))
}

/// Writes the checksum file and the exe into `folder`: an old pair is
/// removed first, each is written under a `.tmp` name and renamed into
/// place, the exe before the `.sha256`, so a half-written file never has a
/// final name. Returns the exe path.
pub(crate) fn write_pair(folder: &Path, name: &str, made: &Made) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder)
        .map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
    let exe = folder.join(name);
    let sum = folder.join(format!("{name}.sha256"));
    for old in [&exe, &sum] {
        match std::fs::remove_file(old) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("cannot remove {}: {error}", old.display())),
        }
    }
    for (path, bytes) in [
        (&exe, made.file.as_slice()),
        (&sum, made.sha256_line.as_bytes()),
    ] {
        let mut tmp = path.clone().into_os_string();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        std::fs::write(&tmp, bytes)
            .map_err(|error| format!("cannot write {}: {error}", tmp.display()))?;
        std::fs::rename(&tmp, path)
            .map_err(|error| format!("cannot move {} into place: {error}", path.display()))?;
    }
    Ok(exe)
}

/// `cargo build --release --locked -p package --bin bin` into `target`.
fn build(root: &Path, target: &Path, package: &str, bin: &str) -> Result<(), String> {
    let status = Command::new("cargo")
        .current_dir(root)
        .env("CARGO_TARGET_DIR", target)
        .args([
            "build",
            "--release",
            "--locked",
            "-p",
            package,
            "--bin",
            bin,
        ])
        .status()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("the release build of {package} failed"))
    }
}

#[cfg(test)]
#[path = "swap_installer-tests.rs"]
mod tests;
