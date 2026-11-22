//! The install record, `runvil-llama.json`, inside the program's own
//! llama.cpp folder (S-13.2).

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

/// The record's file name, inside the install folder.
pub(crate) const RECORD_FILE: &str = "runvil-llama.json";

/// What an install records about itself (S-13.2), in the spec's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Record {
    /// The release, such as `b12503`.
    pub(crate) tag: String,
    /// `cpu`, `cuda`, `rocm`, `vulkan` or `metal`.
    pub(crate) backend: String,
    /// The build file's name.
    pub(crate) asset: String,
    /// The build file's SHA-256, lower-case hex.
    pub(crate) sha256: String,
    /// The build file's size.
    pub(crate) size_bytes: u64,
    /// The program's path relative to the folder, with `/`.
    pub(crate) binary: String,
    /// When it was installed, UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub(crate) installed_at: String,
    /// The backend asked for, or `auto` (S-13.19).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) backend_choice: Option<String>,
    /// Set when the remembered choice had no build (S-13.19).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) backend_choice_unavailable: bool,
    /// NVIDIA's libraries file installed with a CUDA build (S-13.17).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) runtime_asset: Option<String>,
    /// That file's SHA-256, lower-case hex (S-13.17).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) runtime_sha256: Option<String>,
}

impl Record {
    /// The program the record names inside `folder`, if it stays inside
    /// it: a `binary` with `..`, a drive or a root part names nothing.
    pub(crate) fn program_in(&self, folder: &Path) -> Option<PathBuf> {
        let relative = Path::new(&self.binary);
        let inside = !self.binary.is_empty()
            && relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)));
        inside.then(|| folder.join(relative))
    }
}

/// The backends of llama.cpp's official builds a record may name (S-13.2).
pub(crate) const BACKENDS: [&str; 5] = ["cpu", "cuda", "rocm", "vulkan", "metal"];

/// The record in `folder`; `None` when it is missing or cannot be read,
/// so the folder does not count as an install (S-13.2), and when it names
/// a backend that is none of [`BACKENDS`] (the existing Gateway's
/// `cuda-blackwell` build, never used, S-13.21), so the folder counts as
/// someone else's (the owner's answer of 2026-11-21,
/// OVERNIGHT-DECISIONS.md 97).
pub(crate) fn read(folder: &Path) -> Option<Record> {
    let bytes = fs::read(folder.join(RECORD_FILE)).ok()?;
    let record: Record = serde_json::from_slice(&bytes).ok()?;
    BACKENDS
        .contains(&record.backend.as_str())
        .then_some(record)
}

/// Writes `record` in `folder` through a new file and a rename
/// ([`crate::discovery::save`]), so a stop half-way never leaves half a
/// record.
pub(crate) fn write(folder: &Path, record: &Record) -> io::Result<()> {
    let text = serde_json::to_vec_pretty(record).map_err(io::Error::other)?;
    crate::discovery::save(&folder.join(RECORD_FILE), &text)
}

/// `when` as UTC `YYYY-MM-DDTHH:MM:SSZ`.
pub(crate) fn utc_seconds(when: SystemTime) -> Result<String, String> {
    let seconds = when
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_secs();
    let seconds = i64::try_from(seconds).map_err(|error| error.to_string())?;
    time::OffsetDateTime::from_unix_timestamp(seconds)
        .map_err(|error| error.to_string())?
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|error| error.to_string())
}

/// `relative` written with `/` between its parts, as the record keeps it.
pub(crate) fn with_slashes(relative: &Path) -> String {
    relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}
