//! The log sources (S-21.3 to S-21.5): the 10 most recently changed model
//! server logs (`llama-*.log`, regular files only, newest first), then
//! `gateway.log` and its rotated copies, newest first. Each has an id, its
//! family then `:` and the first 16 hexadecimal digits of the SHA-256 of
//! its full path; a caller's id is only compared with the ids of a list
//! made afresh, never turned into a path.

use std::fmt::{self, Write as _};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use super::{KEPT_LOGS, Secrets};

/// How many model server logs are listed (S-21.3).
pub(crate) const MODEL_LOGS: usize = 10;

/// Gives the log files the running model servers write now.
pub(crate) type Writing = Arc<dyn Fn() -> Vec<PathBuf> + Send + Sync>;

/// A log's family (S-21.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) enum Family {
    /// A model server's log (S-1.12).
    #[serde(rename = "llama-server")]
    LlamaServer,
    /// The Gateway's own log (S-21.1).
    #[serde(rename = "gateway")]
    Gateway,
}

impl Family {
    /// Its name, as ids and export folders write it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::LlamaServer => "llama-server",
            Self::Gateway => "gateway",
        }
    }
}

/// One log source (S-21.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct Source {
    /// Its id: the family, `:`, then 16 hexadecimal digits.
    pub(crate) id: String,
    /// Which program writes it.
    pub(crate) family: Family,
    /// Its file name.
    pub(crate) label: String,
    /// Its full path.
    pub(crate) path: String,
    /// Its size in bytes.
    pub(crate) size_bytes: u64,
    /// When it last changed, in seconds since 1970.
    pub(crate) modified_at: u64,
    /// Whether a running model server writes it, or it is the current
    /// `gateway.log`.
    pub(crate) is_current: bool,
}

/// `GET /admin/logs/sources`'s answer (S-21.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct Listed {
    /// The model server logs, then the Gateway's own.
    pub(crate) sources: Vec<Source>,
    /// The log shown when none is asked for: the newest log of a running
    /// model server, else the newest model server log, else
    /// `gateway.log`, else null.
    pub(crate) default_source_id: Option<String>,
    /// The log folder.
    pub(crate) log_dir: String,
}

/// The log routes' service: the log folder, the values hidden by value
/// (S-21.28), what the model servers write now, this run's cursor tag and
/// the one export at a time (S-21.10).
pub(crate) struct Logs {
    /// The log folder, `<home>/.runvil/logs`.
    pub(crate) dir: PathBuf,
    /// The Gateway's key and the saved secrets, hidden by value.
    pub(crate) secrets: Secrets,
    /// The logs the running model servers write.
    writing: Writing,
    /// This run's cursor tag (decision 573).
    pub(crate) tag: u64,
    /// Whether an export is being built.
    pub(crate) exporting: AtomicBool,
    /// The time limits and sizes.
    pub(crate) limits: Limits,
}

impl fmt::Debug for Logs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Logs")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

/// The log routes' time limits and the export's sizes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// Listing or reading a log.
    pub(crate) read: Duration,
    /// Building the export.
    pub(crate) export: Duration,
    /// The most of one log an export holds (S-21.10).
    pub(crate) per_log: u64,
    /// The most of all logs an export holds (S-21.10).
    pub(crate) total: u64,
    /// For tests: how long the file work waits before it starts.
    pub(crate) delay: Duration,
}

impl Limits {
    /// The spec's.
    pub(crate) const SPEC: Self = Self {
        read: Duration::from_secs(10),
        export: Duration::from_secs(60),
        per_log: 8 * 1024 * 1024,
        total: 32 * 1024 * 1024,
        delay: Duration::ZERO,
    };
}

impl Logs {
    /// The logs in `dir`, hiding `secrets`, the running model servers'
    /// logs given by `writing`.
    pub(crate) fn new(dir: PathBuf, secrets: Secrets, writing: Writing) -> Self {
        Self {
            dir,
            secrets,
            writing,
            tag: run_tag(),
            exporting: AtomicBool::new(false),
            limits: Limits::SPEC,
        }
    }

    /// The same logs with `limits`, for tests.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// The sources as they are now (S-21.5).
    pub(crate) fn list(&self) -> Listed {
        let writing = (self.writing)();
        // A folder that cannot be read lists no model server log.
        let mut models: Vec<(PathBuf, fs::Metadata)> = fs::read_dir(&self.dir).map_or_else(
            |_| Vec::new(),
            |entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|entry| {
                        let name = entry.file_name();
                        let name = name.to_string_lossy();
                        name.starts_with("llama-") && name.ends_with(".log")
                    })
                    .filter_map(|entry| regular(&entry.path()).map(|meta| (entry.path(), meta)))
                    .collect()
            },
        );
        models.sort_by_key(|(path, meta)| (std::cmp::Reverse(meta.modified().ok()), path.clone()));
        models.truncate(MODEL_LOGS);
        let mut sources: Vec<Source> = models
            .iter()
            .map(|(path, meta)| source(Family::LlamaServer, path, meta, writing.contains(path)))
            .collect();
        let current = self.dir.join("gateway.log");
        let gateway = std::iter::once(current.clone())
            .chain((1..=KEPT_LOGS).map(|n| self.dir.join(format!("gateway.log.{n}"))));
        for path in gateway {
            if let Some(meta) = regular(&path) {
                let is_current = path == current;
                sources.push(source(Family::Gateway, &path, &meta, is_current));
            }
        }
        let default_source_id = sources
            .iter()
            .find(|one| one.family == Family::LlamaServer && one.is_current)
            .or_else(|| sources.iter().find(|one| one.family == Family::LlamaServer))
            .or_else(|| sources.iter().find(|one| one.is_current))
            .map(|one| one.id.clone());
        Listed {
            sources,
            default_source_id,
            log_dir: self.dir.display().to_string(),
        }
    }
}

/// `path`'s facts when it is a regular file, not a link.
fn regular(path: &Path) -> Option<fs::Metadata> {
    fs::symlink_metadata(path)
        .ok()
        .filter(|meta| meta.file_type().is_file())
}

/// The source of `family` at `path`.
fn source(family: Family, path: &Path, meta: &fs::Metadata, is_current: bool) -> Source {
    let full = path.display().to_string();
    Source {
        id: id(family, &full),
        family,
        label: path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
        path: full,
        size_bytes: meta.len(),
        modified_at: meta
            .modified()
            .ok()
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_secs()),
        is_current,
    }
}

/// The id of the log of `family` at `full` (S-21.3, S-21.4).
pub(crate) fn id(family: Family, full: &str) -> String {
    let digest = Sha256::digest(full.as_bytes());
    let mut id = format!("{}:", family.name());
    for byte in digest.iter().take(8) {
        let _ = write!(id, "{byte:02x}");
    }
    id
}

/// A random tag for this run's cursors; the time when the system gives no
/// random bytes.
fn run_tag() -> u64 {
    use rand::TryRng as _;
    let mut bytes = [0u8; 8];
    if rand::rngs::SysRng.try_fill_bytes(&mut bytes).is_ok() {
        return u64::from_le_bytes(bytes);
    }
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |since| u64::try_from(since.as_nanos()).unwrap_or(1))
}

#[cfg(test)]
#[path = "sources-tests.rs"]
pub(crate) mod tests;
