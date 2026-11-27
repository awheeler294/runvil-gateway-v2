//! Clearing the program's own caches, `POST /admin/caches/clear` (S-19.38),
//! and what a clear would remove now, `clear_size_bytes` and
//! `clear_entry_count` (S-19.34).
//!
//! Only `gateway_runtime` and `gateway_models` are ever emptied, each only
//! when named and only when its folder passes S-19.35's checks, made again
//! right before it is emptied; every other key is answered with its
//! `blocked_reason` and nothing is touched. A folder is refused whole, and
//! nothing touched, when a link or junction now sits on its way from the
//! Gateway's own folder, or when it is, or lies inside, a place Clear never
//! empties (another app's models folder, the Hugging Face cache, a scan or
//! remembered download folder).
//!
//! The emptying itself is [`empty`]. Clear is not limited in time, as
//! Remove from disk is not: an answer before the deleting ends would not be
//! true. The loads and downloads held back go with the disk work, so they
//! last as long as it does, also when the caller goes away. The clear sizes
//! are the same walk without deleting, stopped after two minutes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::empty::{Report, empty};
use super::keep::{self, Inputs, Keeper};
use super::measure::Judge;
use super::plan::Planned;
use super::rows::Owner;
use super::{WALK_LIMIT, answer, locked};
use crate::library::Library;
use crate::library::browse::drives::{Place, place_of};
use crate::library::known::{self, Known};
use crate::library::remove::erase::{compared, resolved};
use crate::settings::protected::is_at_or_inside;

/// Why `folder` (as written) may not be emptied now because of a link: the
/// first link or junction on its way from the Gateway's state folder
/// `state` down to it, `state` included, when it lies there; for another
/// folder, `folder` itself when it is a link. Each folder on the way is
/// compared with `state` by what it is (the same folder however it is
/// spelled, letter case and 8.3 names included). A folder whose text says
/// it lies in `state` while no folder on its way is `state` is refused too:
/// when the way cannot be worked out, nothing is cleared.
fn link_on_the_way(state: &Path, folder: &Path) -> Result<(), String> {
    let is_link = |path: &Path| {
        std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
    };
    let refused = |link: &Path| Err(format!("Cache root is a symlink: {}", link.display()));
    // Where each really leads: the same long name for the same folder.
    let real = |path: &Path| std::fs::canonicalize(path).ok().map(|real| compared(&real));
    let state_real = real(state);
    let mut first_link: Option<&Path> = None;
    for place in folder.ancestors().filter(|place| place.parent().is_some()) {
        if first_link.is_none() && is_link(place) {
            first_link = Some(place);
        }
        if state_real.is_some() && real(place) == state_real {
            return first_link.map_or(Ok(()), refused);
        }
    }
    if is_at_or_inside(folder, state) {
        return Err(format!(
            "Cache root cannot be resolved: {}",
            folder.display()
        ));
    }
    if is_link(folder) {
        return refused(folder);
    }
    Ok(())
}

impl Library {
    /// The local models: freshly read from the disk when `fresh`, else the
    /// last list read when there is one.
    fn known_now(&self, fresh: bool) -> Vec<Known> {
        if !fresh && let Some(last) = locked(&self.last).clone() {
            return last;
        }
        known::scan(&self.models_dir, &self.sources(), &self.local_models())
    }

    /// What clearing the resolved `folder` keeps, with the local models
    /// `known`.
    fn keeper_for(&self, folder: &Path, known: &[Known]) -> Keeper {
        let sources = self.sources();
        let drives = Arc::clone(&self.folders.drives);
        let local = move |place: &Path| place_of(drives.as_ref(), place) == Place::Local;
        let links = self.caches.links();
        let judge = Judge {
            local: &local,
            links: &links,
        };
        let may_touch = |path: &Path| judge.may_touch(path);
        keep::keeper(&Inputs {
            folder,
            own: &self.caches.setup.own,
            models_dir: &self.models_dir,
            sources: &sources,
            known,
            models: &self.models,
            may_touch: &may_touch,
        })
    }

    /// The folder `written` (a row's folder as written) leads to, with what
    /// clearing it keeps, checked right before it is emptied: a link or
    /// junction on its way from the state folder, a folder that no longer
    /// leads where its judged root `root` does, or one that is or lies in a
    /// place Clear never empties, refuses it with why.
    fn checked(
        &self,
        written: &Path,
        root: &Path,
        known: &[Known],
    ) -> Result<(PathBuf, Keeper), String> {
        let state = &self.caches.setup.own.state;
        link_on_the_way(state, written)?;
        let changed = || format!("Cache root cannot be resolved: {}", written.display());
        let folder = resolved(written).map_err(|_| changed())?;
        if resolved(root).map_or(true, |real| compared(&real) != compared(&folder)) {
            return Err(changed());
        }
        let keeper = self.keeper_for(&folder, known);
        match keeper.refusal(&folder, written) {
            Some(reason) => Err(reason),
            None => Ok((folder, keeper)),
        }
    }

    /// What clearing the row `plan` would remove now (S-19.34): bytes and
    /// entries; counting stops after [`WALK_LIMIT`].
    pub(super) fn clear_sizes(&self, plan: &Planned) -> (u64, u64) {
        let known = self.known_now(false);
        let deadline = Instant::now() + WALK_LIMIT;
        plan.row
            .folders
            .iter()
            .zip(&plan.roots)
            .filter_map(|(written, root)| self.checked(written, root, &known).ok())
            .map(|(folder, keeper)| empty(&folder, &keeper, false, Some(deadline)))
            .fold((0, 0), |(size, entries), report| {
                (
                    size.saturating_add(report.freed),
                    entries.saturating_add(report.removed),
                )
            })
    }

    /// Clears the cache `key` (S-19.38), its row judged again now.
    fn clear_one(&self, key: &str, known: &mut Option<Vec<Known>>) -> Report {
        let (planned, _) = self.plan(false, false);
        let Some(plan) = planned.iter().find(|plan| plan.row.key == key) else {
            return Report::refused(format!("Unknown cache key: '{key}'"));
        };
        if plan.row.owner != Owner::OwnCache || plan.blocked.is_some() {
            let reason = answer::blocked_reason(plan).unwrap_or_default();
            tracing::info!("the cache {key} was not cleared: {reason}");
            return Report::refused(reason);
        }
        let known = known.get_or_insert_with(|| self.known_now(true));
        let mut report = Report::default();
        for (written, root) in plan.row.folders.iter().zip(&plan.roots) {
            match self.checked(written, root, known) {
                Ok((folder, keeper)) => report.add(empty(&folder, &keeper, true, None)),
                Err(reason) => {
                    tracing::info!("the cache {key} was not cleared: {reason}");
                    report.errors.push(reason);
                }
            }
        }
        report
    }

    /// Clears the caches `keys` (S-19.38), each once, in order: the results,
    /// with what each freed.
    pub(crate) fn clear_now(&self, keys: &[String]) -> Vec<answer::ClearResult> {
        let mut known: Option<Vec<Known>> = None;
        keys.iter()
            .map(|key| {
                let report = self.clear_one(key, &mut known);
                tracing::info!(
                    "cleared the cache {key}: {} bytes freed, {} entries removed, {} kept, refused or failed",
                    report.freed,
                    report.removed,
                    report.errors.len()
                );
                answer::ClearResult::new(key, report)
            })
            .collect()
    }

    /// [`Self::clear_now`] on a thread of its own, holding `holds` (loads
    /// and downloads held back) until it ends, also when the request goes
    /// away; or why the disk work stopped. Not limited in time (see the
    /// module's notes).
    pub(crate) async fn clear_caches<H: Send + 'static>(
        self: Arc<Self>,
        keys: Vec<String>,
        holds: H,
    ) -> Result<Vec<answer::ClearResult>, String> {
        self.clear_held(keys, holds, || ()).await
    }

    /// [`Self::clear_caches`], the disk work first waiting for `gate`.
    #[cfg(test)]
    pub(crate) async fn clear_caches_paused<H: Send + 'static>(
        self: Arc<Self>,
        keys: Vec<String>,
        holds: H,
        gate: std::sync::mpsc::Receiver<()>,
    ) -> Result<Vec<answer::ClearResult>, String> {
        self.clear_held(keys, holds, move || {
            let _ = gate.recv();
        })
        .await
    }

    /// [`Self::clear_caches`], `before` run first on the disk work's thread.
    async fn clear_held<H: Send + 'static>(
        self: Arc<Self>,
        keys: Vec<String>,
        holds: H,
        before: impl FnOnce() + Send + 'static,
    ) -> Result<Vec<answer::ClearResult>, String> {
        tokio::task::spawn_blocking(move || {
            // Held until the disk work ends, whatever became of the request.
            let _holds = holds;
            before();
            self.clear_now(&keys)
        })
        .await
        .map_err(|error| format!("the disk work stopped: {error}"))
    }
}

#[cfg(test)]
#[path = "clear-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "clear-safety-tests.rs"]
mod safety_tests;

#[cfg(test)]
#[path = "clear-spelling-tests.rs"]
mod spelling_tests;
