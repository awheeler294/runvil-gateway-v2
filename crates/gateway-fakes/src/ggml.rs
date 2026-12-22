//! Fake llama.cpp `ggml-base` and `ggml-vulkan` shared libraries.
//!
//! The Gateway's real hidden Vulkan probe loads these libraries from the
//! model server's folder through its normal FFI. [`install`] compiles a tiny
//! cdylib once per test process (with the Rust compiler, needing no C
//! compiler) and copies it into the folder under both library names, since
//! every copy exports both symbol sets:
//!
//! - Windows: `ggml-base.dll` and `ggml-vulkan.dll`
//! - Linux: `libggml-base.so` and `libggml-vulkan.so`
//! - macOS: `libggml-base.dylib` and `libggml-vulkan.dylib`
//!
//! A test gives the model server's process [`CONTROL_VARIABLE`] naming the
//! control file ([`Control`]); only the fake libraries read it. Each run of
//! `ggml_backend_vk_reg` appends its arguments, as one JSON list, to
//! `<control file>.runs.jsonl` ([`runs`]).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::FakeError;

/// The environment variable naming the fake libraries' control file; read
/// only by the fake libraries, never by the Gateway.
pub const CONTROL_VARIABLE: &str = "RUNVIL_FAKE_GGML";

/// The fake libraries' settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Control {
    /// The devices the fake registry lists.
    pub devices: Vec<Device>,
    /// When not empty, printed on standard error before exiting with 1.
    pub error: String,
    /// Dies of a fault (a signal on Unix, `0xC0000005` on Windows).
    pub crash: bool,
    /// How long the registry call waits first, in milliseconds.
    pub delay_ms: u64,
}

impl Control {
    /// Lists `devices` and exits 0.
    #[must_use]
    pub fn devices(devices: &[Device]) -> Self {
        Self {
            devices: devices.to_vec(),
            ..Self::default()
        }
    }

    /// Prints `message` on standard error and exits 1.
    #[must_use]
    pub fn failed(message: &str) -> Self {
        Self {
            error: message.to_owned(),
            ..Self::default()
        }
    }
}

/// One device the fake registry returns.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Device {
    /// Its device number; spots without a device yield null.
    pub index: u32,
    /// Integrated, discrete, or not known.
    pub integrated: Option<bool>,
    /// Free memory in bytes.
    pub free: u64,
    /// Total memory in bytes.
    pub total: u64,
    /// Its name.
    pub name: String,
    /// Its description; null falls back to the name in the probe.
    pub description: Option<String>,
}

/// The fake libraries' source, compiled at test runtime from
/// `ggml/fixture.rs`.
const SOURCE: &str = include_str!("ggml/fixture.rs");

/// The two library file names the fake is installed under.
fn library_names() -> [&'static str; 2] {
    if cfg!(windows) {
        ["ggml-base.dll", "ggml-vulkan.dll"]
    } else if cfg!(target_os = "macos") {
        ["libggml-base.dylib", "libggml-vulkan.dylib"]
    } else {
        ["libggml-base.so", "libggml-vulkan.so"]
    }
}

/// The path of the record of runs beside the control file at `control_path`.
fn runs_path(control_path: &Path) -> PathBuf {
    let mut name = control_path.as_os_str().to_os_string();
    name.push(".runs.jsonl");
    PathBuf::from(name)
}

/// The compiler that builds the fake libraries: `RUSTC`, then the sibling
/// of Cargo, then `rustc` on `PATH`.
fn rustc() -> PathBuf {
    if let Some(value) = std::env::var_os("RUSTC").filter(|value| !value.is_empty()) {
        return PathBuf::from(value);
    }
    if let Some(cargo) = option_env!("CARGO").map(PathBuf::from)
        && let Some(folder) = cargo.parent()
    {
        let candidate = folder.join(format!("rustc{}", std::env::consts::EXE_SUFFIX));
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("rustc")
}

/// Compiles the fake cdylib once per process and returns its bytes.
fn library_bytes(under: &Path) -> Result<&'static [u8], FakeError> {
    static BYTES: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
    BYTES
        .get_or_init(|| compile(under))
        .as_deref()
        .map_err(|error| FakeError::Process(error.clone()))
}

/// Compiles [`SOURCE`] into a cdylib in a temporary folder under `under`,
/// reads it and removes the folder again.
fn compile(under: &Path) -> Result<Vec<u8>, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let folder = under.join(format!(".runvil-fake-ggml-{}-{stamp}", std::process::id()));
    let built = (|| {
        std::fs::create_dir_all(&folder)
            .map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
        let source = folder.join("fake_ggml.rs");
        let output = folder.join(format!(
            "{}fake_ggml{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        ));
        std::fs::write(&source, SOURCE)
            .map_err(|error| format!("cannot write {}: {error}", source.display()))?;
        let compiler = rustc();
        let built = Command::new(&compiler)
            .args([
                "--edition=2021",
                "--crate-type=cdylib",
                "--crate-name=fake_ggml",
            ])
            .arg("-o")
            .arg(&output)
            .arg(&source)
            .output()
            .map_err(|error| format!("cannot run {}: {error}", compiler.display()));
        match built {
            Ok(result) if result.status.success() => std::fs::read(&output)
                .map_err(|error| format!("cannot read {}: {error}", output.display())),
            Ok(result) => Err(format!(
                "{} failed: {}",
                compiler.display(),
                String::from_utf8_lossy(&result.stderr)
            )),
            Err(error) => Err(error),
        }
    })();
    let _ = std::fs::remove_dir_all(&folder);
    built
}

/// Installs the fake ggml libraries into `folder` and writes `control` at
/// `control_path`.
///
/// # Errors
///
/// When the fake libraries cannot be compiled or written, or the settings
/// cannot be written.
pub fn install(folder: &Path, control_path: &Path, control: &Control) -> Result<(), FakeError> {
    let bytes = library_bytes(folder)?;
    for name in library_names() {
        let path = folder.join(name);
        std::fs::write(&path, bytes).map_err(|source| FakeError::Io {
            action: "write the fake ggml library to",
            path,
            source,
        })?;
    }
    write_control(control_path, control)
}

/// Replaces the settings at `control_path`.
///
/// # Errors
///
/// When the settings cannot be written.
pub fn write_control(control_path: &Path, control: &Control) -> Result<(), FakeError> {
    crate::write_json(control_path, control)
}

/// The arguments of each probe run that reached the fake libraries so far,
/// in order.
///
/// # Errors
///
/// When the record cannot be read.
pub fn runs(control_path: &Path) -> Result<Vec<Vec<String>>, FakeError> {
    let path = runs_path(control_path);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(FakeError::Io {
                action: "read",
                path,
                source,
            });
        }
    };
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str(line).map_err(|source| FakeError::Json {
                path: path.clone(),
                source,
            })
        })
        .collect()
}
