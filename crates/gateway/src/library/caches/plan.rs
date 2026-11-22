//! Each row's folders judged before anything is measured (S-19.35): the
//! places the checks compare with, the earlier Hugging Face cache locations
//! (S-2.17), and for the Hugging Face rows the same folder in every known
//! home, none inside another. Split from `caches.rs` to keep each file
//! under 500 lines.

use std::fs;
use std::path::{Path, PathBuf};

use super::EARLIER;
use super::measure::{self, Guard, Judge, Named, Root};
use super::rows::{self, Env, Owner, Row};
use crate::library::disk::links::{plain, read_judged};

/// A row once its folders are judged.
#[derive(Debug, Clone)]
pub(super) struct Planned {
    /// The row.
    pub(super) row: Row,
    /// Its `paths`.
    pub(super) paths: Vec<PathBuf>,
    /// Its `measured_paths`.
    pub(super) measured_paths: Vec<PathBuf>,
    /// The folders to walk, as the disk names them.
    pub(super) roots: Vec<PathBuf>,
    /// The first failed check's message.
    pub(super) blocked: Option<String>,
}

/// The earlier Hugging Face cache locations in `history`
/// (`hf-cache-history.toml`'s `locations`, S-2.17): at most [`EARLIER`],
/// absolute paths only; none when it may not be read.
pub(super) fn earlier(history: &Path, judge: &Judge<'_>) -> Vec<PathBuf> {
    if !judge.may_touch(history) {
        return Vec::new();
    }
    let Some(text) =
        read_judged(history, 64 * 1024).and_then(|bytes| String::from_utf8(bytes).ok())
    else {
        return Vec::new();
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    table
        .get("locations")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .take(EARLIER)
        .collect()
}

/// The places of `rows` that the checks compare with (S-19.35).
pub(super) fn guard(env: &Env<'_>, rows: &[Row], judge: &Judge<'_>) -> Guard {
    let named = |places: Vec<PathBuf>| -> Vec<Named> {
        places
            .into_iter()
            .map(|place| Named::new(place, judge))
            .collect()
    };
    let held = rows
        .iter()
        .filter(|row| row.opt_in || row.patterns)
        .flat_map(|row| {
            row.folders
                .iter()
                .map(|folder| (row.key, Named::new(folder.clone(), judge), row.patterns))
        })
        .collect();
    Guard {
        protected: named(env.protected()),
        protected_for_own: named(env.protected_for_own()),
        program: named(env.own.all()),
        held,
    }
}

/// `row` with its folders judged; for the Hugging Face rows, the same
/// folder in every known home too, none inside another (the outer kept).
pub(super) fn planned(row: Row, guard: &Guard, judge: &Judge<'_>) -> Planned {
    let own = row.owner.is_own();
    let mut paths: Vec<PathBuf> = Vec::new();
    // Where each shown folder really leads, so each is shown once.
    let mut shown_leads: Vec<PathBuf> = Vec::new();
    let mut found: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut blocked = None;
    let mut show = |folder: &Path, leads: PathBuf, paths: &mut Vec<PathBuf>| {
        if !shown_leads.iter().any(|known| rows::same(known, &leads)) {
            shown_leads.push(leads);
            paths.push(folder.to_path_buf());
        }
    };
    for folder in &row.folders {
        match measure::judged(folder, row.key, own, guard, judge) {
            Root::Away => {}
            Root::Blocked(shown, reason) => {
                if shown {
                    // Shown only once judged: `judged` looked at it.
                    let leads = fs::canonicalize(folder)
                        .ok()
                        .and_then(|real| plain(&real))
                        .unwrap_or_else(|| folder.clone());
                    show(folder, leads, &mut paths);
                }
                blocked.get_or_insert(reason);
            }
            Root::Folder(real) => {
                show(folder, real.clone(), &mut paths);
                if !found.iter().any(|(_, known)| rows::same(known, &real)) {
                    found.push((folder.clone(), real));
                }
            }
        }
    }
    if row.owner == Owner::HuggingFace {
        for folder in &row.also {
            if let Root::Folder(real) = measure::judged(folder, row.key, own, guard, judge)
                && !found.iter().any(|(_, known)| rows::same(known, &real))
            {
                found.push((folder.clone(), real));
            }
        }
        let all = found.clone();
        found.retain(|(_, real)| {
            !all.iter().any(|(_, other)| {
                !rows::same(other, real) && crate::settings::protected::is_at_or_inside(real, other)
            })
        });
    }
    let measured_paths = if row.owner == Owner::HuggingFace {
        found.iter().map(|(shown, _)| shown.clone()).collect()
    } else {
        paths.clone()
    };
    Planned {
        roots: found.into_iter().map(|(_, real)| real).collect(),
        row,
        paths,
        measured_paths,
        blocked,
    }
}
