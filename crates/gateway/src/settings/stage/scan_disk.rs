//! S-19.16's steps on disk (5, 6, 9 and 10) in a staged edit: only for a
//! `[local] scan_dirs` folder the edit adds or changes against
//! `gateway.toml` on disk, so a saved folder that is missing now is kept
//! (and reported, S-19.18). A folder is compared by where it leads, letter
//! case ignored on Windows; changing only its `subfolders` switch is no
//! change (decision of 16.45). A folder written twice is looked at once,
//! its problem said once. Each refusal reads `local.scan_dirs (<folder>):
//! <message>`, `<folder>` as written without surrounding spaces.
//!
//! A slow drive never holds the edit up: each folder is looked at on a
//! thread of its own, all of them waited for at most [`WAIT`] in all (less
//! when the request stops waiting sooner). A folder not answered by then is
//! refused with step 10's words, `Path is not readable`, and the log says it
//! did not answer in time (decision of 16.45). While a look at a folder from
//! an earlier edit still runs, the folder is refused so at once and no
//! second look starts, so stuck looks never pile up.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use toml::Table;

use super::Place;
use crate::library::disk::scan::{FolderSource, checked_against};
use crate::settings::problem::{Place as Spot, Problem};
use crate::settings::protected::{is_at_or_inside, system_folders};
use crate::settings::scan_dirs::{accepted, placed};

/// How long a staged edit waits for its new folders, in all.
pub(super) const WAIT: Duration = Duration::from_secs(10);

/// The setting's name in messages.
const SETTING: &str = "local.scan_dirs";

/// S-19.16 step 10's message, also for a folder not answered in time.
const NOT_READABLE: &str = "Path is not readable";

/// What runs S-19.16's steps on disk for one folder: its text and where it
/// leads; the folder as resolved, or the refusal's message.
pub(crate) type Check = Arc<dyn Fn(&str, &Path) -> Result<PathBuf, String> + Send + Sync>;

/// The folders being looked at now, by any staged edit.
static LOOKING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The right to look at one folder; free again once dropped.
struct Claim(PathBuf);

impl Claim {
    /// The right to look at `folder`, unless a look at it runs already.
    fn take(folder: &Path) -> Option<Self> {
        let mut looking = LOOKING.lock().unwrap_or_else(PoisonError::into_inner);
        if looking.iter().any(|other| same(other, folder)) {
            return None;
        }
        looking.push(folder.to_path_buf());
        Some(Self(folder.to_path_buf()))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut looking = LOOKING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = looking.iter().position(|other| *other == self.0) {
            looking.swap_remove(at);
        }
    }
}

/// Whether `one` and `other` are the same folder, from their text (letter
/// case ignored on Windows).
fn same(one: &Path, other: &Path) -> bool {
    is_at_or_inside(one, other) && is_at_or_inside(other, one)
}

/// The problems of S-19.16's steps on disk for the folders the staged file
/// `staged` adds or changes against the file on disk `disk` (both with
/// their references resolved), the system's variables read through the
/// place's `var_os`.
pub(super) fn problems(place: &Place<'_>, staged: &Table, disk: &Table) -> Vec<Problem> {
    let systems = system_folders(place.var_os);
    let check: Check = Arc::new(move |text: &str, at: &Path| {
        checked_against(text, at, FolderSource::File, &systems)
    });
    let limit = place.deadline.map_or(WAIT, |deadline| {
        WAIT.min(deadline.saturating_duration_since(Instant::now()))
    });
    problems_with(place, staged, disk, limit, &check)
}

/// [`problems`], each folder looked at by `check`, all waited for at most
/// `limit`.
pub(super) fn problems_with(
    place: &Place<'_>,
    staged: &Table,
    disk: &Table,
    limit: Duration,
    check: &Check,
) -> Vec<Problem> {
    let home = &place.places.home;
    let base = place
        .settings_file
        .parent()
        .unwrap_or_else(|| Path::new(""));
    let listed = |table: &Table| {
        accepted(
            table
                .get("local")
                .and_then(toml::Value::as_table)
                .and_then(|local| local.get("scan_dirs")),
        )
    };
    let saved: Vec<PathBuf> = listed(disk)
        .into_iter()
        .map(|(_, text, _)| placed(&text, home, base))
        .collect();
    let mut new: Vec<(usize, String, PathBuf)> = Vec::new();
    for (index, text, _) in listed(staged) {
        let at = placed(&text, home, base);
        let known = saved
            .iter()
            .chain(new.iter().map(|(_, _, earlier)| earlier));
        if !known.into_iter().any(|folder| same(folder, &at)) {
            new.push((index, text, at));
        }
    }
    if new.is_empty() {
        return Vec::new();
    }
    let answers = looked_at(&new, limit, check);
    new.into_iter()
        .zip(answers)
        .filter_map(|((index, text, _), answer)| {
            let message = match answer {
                Some(Ok(_)) => return None,
                Some(Err(message)) => message,
                None => {
                    tracing::warn!(
                        "the scan folder {text} did not answer in time; the staged edit is refused"
                    );
                    NOT_READABLE.to_owned()
                }
            };
            let at = Spot::setting(SETTING).at(index);
            Some(Problem::at(at, format!("{SETTING} ({text}): {message}")))
        })
        .collect()
}

/// Each folder of `new` looked at by `check` on a thread of its own, all
/// waited for at most `limit`: its answer, `None` when it gave none in time
/// (or a look at it from an earlier edit still runs).
fn looked_at(
    new: &[(usize, String, PathBuf)],
    limit: Duration,
    check: &Check,
) -> Vec<Option<Result<PathBuf, String>>> {
    let deadline = Instant::now() + limit;
    let (sender, received) = mpsc::channel();
    let mut answers: Vec<Option<Result<PathBuf, String>>> = vec![None; new.len()];
    let mut waiting = 0usize;
    for (slot, (_, text, at)) in new.iter().enumerate() {
        let Some(claim) = Claim::take(at) else {
            continue;
        };
        let (sender, check, text, at) =
            (sender.clone(), Arc::clone(check), text.clone(), at.clone());
        let started = std::thread::Builder::new()
            .name("scan-folder-check".to_owned())
            .spawn(move || {
                let _claim = claim;
                let _ = sender.send((slot, check(&text, &at)));
            });
        match started {
            Ok(_) => waiting += 1,
            Err(error) => tracing::warn!("a scan folder's check could not start: {error}"),
        }
    }
    drop(sender);
    while waiting > 0 {
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok((slot, answer)) = received.recv_timeout(left) else {
            break;
        };
        if let Some(place) = answers.get_mut(slot) {
            *place = Some(answer);
        }
        waiting -= 1;
    }
    answers
}

#[cfg(test)]
#[path = "scan_disk-tests.rs"]
mod tests;
