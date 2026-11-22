//! The answers of `GET /admin/caches` (S-19.36) and `GET /admin/caches/{key}`
//! (S-19.37): each row's fields from its judged folders and sizes, the
//! totals, and the breakdown's entries. Split from `caches.rs` to keep each
//! file under 500 lines.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;

use super::Measured;
use super::plan::Planned;
use super::rows::Owner;

/// One row of `GET /admin/caches` (S-19.36).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
// Written in place, not as a named shape, so the page's generated types
// (`web/src/types/api.ts`) stay under 500 lines.
#[schemars(inline)]
pub(crate) struct CacheRow {
    /// The row's name.
    key: &'static str,
    /// `packages`, `compile`, `models` or `gateway`.
    group: &'static str,
    /// Whether it is only ever cleared when named.
    opt_in: bool,
    /// Its folders that are folders now, each once.
    paths: Vec<String>,
    /// The folders measured.
    measured_paths: Vec<String>,
    /// The bytes of every file below its measured folders.
    size_bytes: u64,
    /// The entries directly in its measured folders.
    entry_count: u64,
    /// For the Hugging Face rows, the bytes on the drive the system runs
    /// from; else null.
    system_disk_bytes: Option<u64>,
    /// Whether it has any folder.
    present: bool,
    /// Whether "clear" may empty it (the program's own caches only).
    clearable: bool,
    /// What a clear would remove now, in bytes.
    clear_size_bytes: u64,
    /// What a clear would remove now, in entries.
    clear_entry_count: u64,
    /// Why it is not cleared, or null.
    blocked_reason: Option<String>,
}

/// `GET /admin/caches`'s answer (S-19.36).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(inline)]
pub(crate) struct Sizes {
    /// The rows, in order.
    caches: Vec<CacheRow>,
    /// The sizes of the present rows, added up.
    total_bytes: u64,
    /// The clear sizes of the present, clearable rows that are not opt-in.
    clearable_bytes: u64,
    /// The free space on the drive of `<home>/.runvil`, else of the home
    /// folder; null when neither can be read.
    free_bytes: Option<u64>,
    /// That drive's size, or null.
    total_disk_bytes: Option<u64>,
    /// Whether a row is still being measured in the background.
    refreshing: bool,
}

/// One entry of `GET /admin/caches/{key}` (S-19.37).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(inline)]
pub(crate) struct Entry {
    /// Its name.
    name: String,
    /// Its path.
    path: String,
    /// Its size (a folder's being its walk).
    size_bytes: u64,
}
/// `planned`'s row of the answer, with `measured`.
pub(super) fn answered(planned: &Planned, measured: Measured) -> CacheRow {
    let text = |paths: &[PathBuf]| -> Vec<String> {
        paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    };
    let row = &planned.row;
    let clearable = row.owner == Owner::OwnCache;
    let blocked_reason = planned.blocked.clone().or_else(|| match row.owner {
        Owner::HuggingFace => {
            Some("The Gateway never deletes from the Hugging Face cache.".to_owned())
        }
        Owner::Other => Some(
            "This cache belongs to another program; the Gateway only clears its own.".to_owned(),
        ),
        Owner::OwnKept(reason) => Some(reason.to_owned()),
        Owner::OwnCache => None,
    });
    CacheRow {
        key: row.key,
        group: row.group,
        opt_in: row.opt_in,
        paths: text(&planned.paths),
        measured_paths: text(&planned.measured_paths),
        size_bytes: measured.size,
        entry_count: measured.entries,
        system_disk_bytes: (row.owner == Owner::HuggingFace).then_some(measured.system_disk),
        present: !planned.paths.is_empty() || !planned.measured_paths.is_empty(),
        clearable,
        clear_size_bytes: if clearable { measured.size } else { 0 },
        clear_entry_count: if clearable { measured.entries } else { 0 },
        blocked_reason,
    }
}

/// The answer of `caches`, with the home drive's size and free space
/// `space` and `refreshing`: `total_bytes` adds up the present rows' sizes,
/// `clearable_bytes` the clear sizes of the present, clearable rows that
/// are not opt-in.
pub(super) fn sizes(caches: Vec<CacheRow>, space: Option<(u64, u64)>, refreshing: bool) -> Sizes {
    let present = caches.iter().filter(|row| row.present);
    let total_bytes = present.clone().map(|row| row.size_bytes).sum();
    let clearable_bytes = present
        .filter(|row| row.clearable && !row.opt_in)
        .map(|row| row.clear_size_bytes)
        .sum();
    Sizes {
        caches,
        total_bytes,
        clearable_bytes,
        free_bytes: space.map(|(_, free)| free),
        total_disk_bytes: space.map(|(total, _)| total),
        refreshing,
    }
}

/// The breakdown's entry `name` at `path`, of `size_bytes`.
pub(super) fn entry(name: String, path: &Path, size_bytes: u64) -> Entry {
    Entry {
        name,
        path: path.to_string_lossy().into_owned(),
        size_bytes,
    }
}
