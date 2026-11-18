//! Finding an up-to-date `runvil-gateway` executable.
//!
//! The first time a test process asks, the harness runs `cargo build` for
//! the executable (the `dev` profile, the one with debug assertions) and
//! takes its path from Cargo's own report, so the executable is never stale
//! or missing and no folder layout is guessed, whether the tests run under
//! `cargo nextest` or `cargo test`. Cargo does nothing when it is already up
//! to date. Then it checks the executable has the test safeguard (R-41):
//! started with a home folder outside the temporary folder, it must refuse
//! with a `test safeguard` message. An executable without it is never used.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use crate::HarnessError;
use crate::launch::{Finished, run_program};

/// How long the safeguard probe may run before it is stopped and the
/// executable rejected: short, so a broken safeguard has little time.
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// The workspace root, two folders above this crate.
fn workspace_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .ancestors()
        .nth(2)
        .map_or_else(|| manifest.to_path_buf(), Path::to_path_buf)
}

/// The text of the JSON string field `field` in a one-line Cargo message,
/// with its escapes worked out; `None` when it is missing or not a string.
fn json_string(message: &str, field: &str) -> Option<String> {
    let key = format!("\"{field}\":\"");
    let start = message.find(&key)? + key.len();
    let mut text = String::new();
    let mut chars = message[start..].chars();
    loop {
        match chars.next()? {
            '"' => return Some(text),
            '\\' => text.push(match chars.next()? {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                'b' => '\u{8}',
                'f' => '\u{c}',
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    u32::from_str_radix(&hex, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .unwrap_or('\u{fffd}')
                }
                other => other,
            }),
            c => text.push(c),
        }
    }
}

/// The path in a Cargo JSON message's `"executable":"..."` field, if any.
fn executable_in(message: &str) -> Option<PathBuf> {
    json_string(message, "executable").map(PathBuf::from)
}

/// The message for a failed build: the compiler's messages (from Cargo's
/// JSON report on standard output), then Cargo's own standard error.
fn build_failure(bin: &str, stdout: &str, stderr: &str) -> String {
    let compiler: Vec<String> = stdout
        .lines()
        .filter(|line| line.contains("\"reason\":\"compiler-message\""))
        .filter_map(|line| json_string(line, "rendered"))
        .collect();
    format!(
        "cargo build of {bin} failed:\n{}{}",
        compiler.concat(),
        stderr.trim()
    )
}

/// Builds the program `bin` of the package `package` and returns the path
/// Cargo reports for it.
fn build(package: &str, bin: &str) -> Result<PathBuf, HarnessError> {
    let output = Command::new(env!("CARGO"))
        .args(["build", "--locked", "--quiet", "--package", package])
        .args(["--bin", bin, "--message-format", "json"])
        .current_dir(workspace_root())
        .stdin(Stdio::null())
        .output()
        .map_err(|error| HarnessError::Executable(format!("cannot run cargo build: {error}")))?;
    if !output.status.success() {
        return Err(HarnessError::Executable(build_failure(
            bin,
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        )));
    }
    let messages = String::from_utf8_lossy(&output.stdout);
    let exe = messages.lines().filter_map(executable_in).next_back();
    match exe {
        Some(exe) if exe.is_file() => Ok(exe),
        Some(exe) => Err(HarnessError::Executable(format!(
            "cargo build reported {}, which is missing",
            exe.display()
        ))),
        None => Err(HarnessError::Executable(format!(
            "cargo build did not report where {bin} is"
        ))),
    }
}

/// Starts `exe` with its home in the build's own `tmp` folder (beside the
/// profile folder), which is outside the computer's temporary folder but
/// harmless, and expects the safeguard to refuse.
fn probe(exe: &Path) -> Result<(), HarnessError> {
    let target_dir = exe.ancestors().nth(2).unwrap_or(exe);
    let home = target_dir
        .join("tmp")
        .join("gateway-conformance-probe")
        .join("home");
    let temp = std::env::temp_dir();
    let mut command = Command::new(exe);
    command.env_clear();
    for name in ["SystemRoot", "SystemDrive", "windir"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    for name in ["USERPROFILE", "HOME"] {
        command.env(name, &home);
    }
    for name in ["TMP", "TEMP", "TMPDIR"] {
        command.env(name, &temp);
    }
    let Finished { status, stderr, .. } = run_program(command, PROBE_TIMEOUT)?;
    if !status.success() && stderr.starts_with("test safeguard") {
        return Ok(());
    }
    Err(HarnessError::Executable(format!(
        "{} started with its home at {}, outside the temporary folder {}, without the test safeguard refusing ({status}); it must be a test build (with debug assertions), so it is not used",
        exe.display(),
        home.display(),
        temp.display()
    )))
}

/// The up-to-date `runvil-gateway` executable, built and checked once per
/// test process.
///
/// # Errors
///
/// When it cannot be built, or has no test safeguard.
pub fn gateway_exe() -> Result<PathBuf, HarnessError> {
    static FOUND: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let found =
                build("gateway", "runvil-gateway").and_then(|exe| probe(&exe).map(|()| exe));
            found.map_err(|error| error.to_string())
        })
        .clone()
        .map_err(HarnessError::Executable)
}

/// The up-to-date fake program `bin` of `gateway-fakes` (`fake-github`,
/// `fake-llama-server`), built once per test process.
///
/// # Errors
///
/// When it cannot be built.
pub fn fake_exe(bin: &str) -> Result<PathBuf, HarnessError> {
    static FOUND: Mutex<Vec<(String, PathBuf)>> = Mutex::new(Vec::new());
    let mut found = FOUND.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, exe)) = found.iter().find(|(name, _)| name == bin) {
        return Ok(exe.clone());
    }
    let exe = build("gateway-fakes", bin)?;
    found.push((bin.to_owned(), exe.clone()));
    Ok(exe)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{build_failure, executable_in};

    #[test]
    fn executable_paths_are_read_from_cargo_messages() {
        let message =
            r#"{"reason":"compiler-artifact","executable":"C:\\a \"b\"\\c.exe","fresh":true}"#;
        assert_eq!(
            executable_in(message),
            Some(PathBuf::from(r#"C:\a "b"\c.exe"#))
        );
        assert_eq!(executable_in(r#"{"executable":null}"#), None);
        assert_eq!(
            executable_in(r#"{"executable":"\u00e9"}"#),
            Some(PathBuf::from("\u{e9}"))
        );
    }

    #[test]
    fn failure_messages_include_the_compiler_output() {
        let stdout = concat!(
            r#"{"reason":"compiler-artifact","executable":null}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"rendered":"error[E0425]: cannot find value `x`\n --> src\\main.rs:3:5\n","level":"error"}}"#,
            "\n",
            r#"{"reason":"build-finished","success":false}"#,
        );
        let text = build_failure(
            "runvil-gateway",
            stdout,
            "error: could not compile `gateway`",
        );
        assert!(
            text.contains("error[E0425]: cannot find value `x`\n --> src\\main.rs:3:5"),
            "{text}"
        );
        assert!(text.contains("could not compile `gateway`"), "{text}");
    }
}
