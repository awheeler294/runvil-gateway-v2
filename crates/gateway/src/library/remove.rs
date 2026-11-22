//! Remove from disk (S-19.24 to S-19.26), `POST /admin/library/remove`,
//! and what it would free (S-19.28), `POST /admin/library/remove-preview`.
//! Its routes are in [`routes`]; the deleting itself in [`erase`].
//!
//! Only a version the Gateway downloaded into its models folder is
//! removable (`removable` in the library, S-19.14): its files and its
//! download record are the targets. A file a `[[local_model]]` entry names
//! by its path is never removed (S-19.26), nor a file put into the models
//! folder by hand (S-19.43 is on the later list). Before anything is
//! unloaded or deleted, every target that exists must sit (its folders
//! resolved, a link at its end taken as the link) in the resolved models
//! folder; then each is deleted through [`erase`], which checks again on
//! the very file it deletes and never follows a link at the end (S-19.26).
//! A target another listed model also uses, compared where each really
//! leads, is kept and not counted (S-19.25); a link, or a file another
//! name keeps, frees nothing. Empty folders are left.

pub(crate) mod erase;
pub(in crate::library) mod routes;

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::Library;
use super::disk::Sources;
use super::found::record_file;
use super::known::{self, Known};
use crate::download::fetch::part_path;
use crate::download::pick::parse_source;
use erase::{Refused, delete_inside, is_inside, located, measure_inside, resolved};

/// Why a model is not removed, nothing deleted (S-19.24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// No model has that name.
    NotFound,
    /// The model has no files on disk.
    NotOnDisk(String),
    /// A file a `[[local_model]]` entry names by its path (S-19.26).
    SetByPath(String),
    /// Not a download of the Gateway's, so not removable here.
    NotTheGateways(String),
    /// In the Hugging Face cache, which is never written (S-19.24).
    InHfCache(String),
    /// The models folder does not exist.
    NoModelsFolder,
    /// A target leads outside the models folder: where.
    Outside(PathBuf),
}

/// What became of a removal that went ahead.
#[derive(Debug)]
pub(crate) enum Failure {
    /// Refused after all (the disk changed meanwhile).
    Refused(Refusal),
    /// A deletion failed: the file and why (S-19.24's 500).
    Delete(PathBuf, io::Error),
    /// The disk work itself failed.
    Task(String),
}

/// A model Remove from disk may go ahead with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    /// Its name.
    pub(crate) name: String,
    /// Its repo, `org/repo`.
    pub(crate) repo: Option<String>,
}

/// `path` written for comparing, as [`erase`] compares.
fn compared(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

/// `known`'s targets: its files, then its download record when it has one.
fn targets(models_dir: &Path, known: &Known) -> Vec<PathBuf> {
    let mut targets = known.files.clone().unwrap_or_default();
    let record = known
        .repo
        .as_deref()
        .and_then(|repo| parse_source(repo).ok())
        .and_then(|source| record_file(models_dir, &source.org, &source.repo, &source.quant));
    targets.extend(record);
    targets
}

/// Whether `known` may be removed at all (S-19.24, S-19.26), before its
/// paths are looked at.
fn removable(known: &Known) -> Result<(), Refusal> {
    if known.files.is_none() {
        return Err(Refusal::NotOnDisk(known.name.clone()));
    }
    match (known.removable, known.added_by, known.location) {
        (true, _, _) => Ok(()),
        // A cache version, or a download (an entry's included) with a file
        // in the cache: S-19.24's cache text comes first.
        (false, "hf_cache", _) | (false, _, Some("hf_cache")) => {
            Err(Refusal::InHfCache(known.name.clone()))
        }
        (false, "config", _) => Err(Refusal::SetByPath(known.name.clone())),
        (false, _, _) => Err(Refusal::NotTheGateways(known.name.clone())),
    }
}

/// The resolved models folder, when every target of `targets` that exists
/// sits inside it (S-19.24's check, made before anything is deleted; a link
/// is checked where it sits, as only the link is deleted, S-19.26).
fn checked(models_dir: &Path, targets: &[PathBuf]) -> Result<PathBuf, Refusal> {
    let folder = resolved(models_dir).map_err(|_| Refusal::NoModelsFolder)?;
    if !folder.is_dir() {
        return Err(Refusal::NoModelsFolder);
    }
    for target in targets {
        match located(target) {
            Ok(real) if is_inside(&folder, &real) => {}
            Ok(real) => return Err(Refusal::Outside(real)),
            // Gone, or unreadable: deleting it will tell.
            Err(_) => {}
        }
    }
    Ok(folder)
}

/// Where the files of every listed model in `known` for which `skip` is
/// false really lead (S-19.25).
fn used_by_others(known: &[Known], skip: impl Fn(&Known) -> bool) -> HashSet<String> {
    known
        .iter()
        .filter(|model| !skip(model))
        .flat_map(|model| model.files.iter().flatten())
        .filter_map(|file| resolved(file).ok())
        .map(|real| compared(&real))
        .collect()
}

/// The model named exactly `name` in `known`, checked for removal: its
/// targets and the resolved models folder.
fn plan_of(
    models_dir: &Path,
    known: &[Known],
    name: &str,
) -> Result<(Vec<PathBuf>, PathBuf), Refusal> {
    let model = known
        .iter()
        .find(|model| model.name == name)
        .ok_or_else(|| Refusal::NotOnDisk(name.to_owned()))?;
    removable(model)?;
    let targets = targets(models_dir, model);
    let folder = checked(models_dir, &targets)?;
    Ok((targets, folder))
}

/// Removes the model named exactly `name` from `models_dir` (S-19.24),
/// reading the disk afresh (the other `sources` too, only read, for what
/// other models use): the bytes freed.
pub(super) fn remove_now(
    models_dir: &Path,
    sources: &Sources,
    local_models: &[crate::settings::LocalModel],
    name: &str,
) -> Result<u64, Failure> {
    let known = known::scan(models_dir, sources, local_models);
    let (targets, folder) = plan_of(models_dir, &known, name).map_err(Failure::Refused)?;
    let shared = used_by_others(&known, |model| model.name == name);
    let mut freed = 0u64;
    for target in &targets {
        if let Ok(real) = resolved(target)
            && shared.contains(&compared(&real))
        {
            tracing::info!("kept {}: another model uses it", target.display());
            continue;
        }
        match delete_inside(&folder, target) {
            Ok(size) => freed = freed.saturating_add(size.unwrap_or(0)),
            Err(Refused::Outside(real)) => return Err(Failure::Refused(Refusal::Outside(real))),
            Err(Refused::Failed(path, error)) => return Err(Failure::Delete(path, error)),
        }
        // Its unfinished copy too; errors on that are ignored (S-19.24).
        if let Err(refused) = delete_inside(&folder, &part_path(target)) {
            tracing::warn!("an unfinished file was left: {refused:?}");
        }
    }
    tracing::info!("removed {name} from disk: {freed} bytes freed");
    Ok(freed)
}

/// What removing the models of `known` whose repo is `repo` (and, with
/// `version`, whose quant is it), letter case ignored, would free in
/// `models_dir` (S-19.28): each removable one's targets, each once, where
/// they really lead, and only when no model outside them uses them.
pub(super) fn would_free(
    models_dir: &Path,
    known: &[Known],
    repo: &str,
    version: Option<&str>,
) -> u64 {
    let matches = |model: &Known| {
        let source = model
            .repo
            .as_deref()
            .and_then(|repo| parse_source(repo).ok());
        source.is_some_and(|source| {
            source.repo_name().eq_ignore_ascii_case(repo)
                && version.is_none_or(|version| source.quant.eq_ignore_ascii_case(version))
        })
    };
    let shared = used_by_others(known, matches);
    let mut counted = HashSet::new();
    let mut total = 0u64;
    for model in known.iter().filter(|model| matches(model)) {
        let Ok((targets, folder)) = plan_of(models_dir, known, &model.name) else {
            continue;
        };
        for target in targets {
            // Kept when another model uses what it leads to (S-19.25).
            if resolved(&target).is_ok_and(|real| shared.contains(&compared(&real))) {
                continue;
            }
            // Each name counted once, as removing deletes it (and frees
            // nothing for a link or a file another name keeps).
            let Ok(place) = located(&target) else {
                continue;
            };
            if counted.insert(compared(&place))
                && let Ok(Some(size)) = measure_inside(&folder, &target)
            {
                total = total.saturating_add(size);
            }
        }
    }
    total
}

impl Library {
    /// The model `given` names (its name, a location code or a public
    /// name), checked for Remove from disk before anything is unloaded
    /// (S-19.24); or why the disk could not be read.
    pub(crate) async fn removal(
        self: Arc<Self>,
        given: &str,
    ) -> Result<Result<Plan, Refusal>, String> {
        let deadline = Instant::now() + self.wait;
        let known = self.current(deadline).await?;
        let Some(model) = self.named(known.clone(), given) else {
            return Ok(Err(Refusal::NotFound));
        };
        let library = Arc::clone(&self);
        let name = model.name.clone();
        let checked = tokio::task::spawn_blocking(move || {
            plan_of(&library.models_dir, &known, &name).map(|_| ())
        })
        .await
        .map_err(|error| format!("the disk work stopped: {error}"))?;
        Ok(checked.map(|()| Plan {
            repo: model
                .repo
                .as_deref()
                .and_then(|repo| parse_source(repo).ok())
                .map(|source| source.repo_name()),
            name: model.name,
        }))
    }

    /// Removes the model named exactly `name` from disk (S-19.24), on a
    /// thread of its own: the bytes freed. Not limited in time: an answer
    /// before the deleting ends would not be true.
    pub(crate) async fn remove(self: Arc<Self>, name: String) -> Result<u64, Failure> {
        let library = Arc::clone(&self);
        tokio::task::spawn_blocking(move || {
            remove_now(
                &library.models_dir,
                &library.sources,
                &library.local_models,
                &name,
            )
        })
        .await
        .map_err(|error| Failure::Task(format!("the disk work stopped: {error}")))?
    }

    /// What Remove from disk would free for `repo`, or one `version` of it
    /// (S-19.28); or why the disk could not be read in time.
    pub(crate) async fn preview(
        self: Arc<Self>,
        repo: String,
        version: Option<String>,
    ) -> Result<u64, String> {
        let deadline = Instant::now() + self.wait;
        let known = self.current(deadline).await?;
        let library = Arc::clone(&self);
        let work = tokio::task::spawn_blocking(move || {
            would_free(&library.models_dir, &known, &repo, version.as_deref())
        });
        match tokio::time::timeout(super::left(deadline), work).await {
            Ok(Ok(freed)) => Ok(freed),
            Ok(Err(error)) => Err(format!("the disk work stopped: {error}")),
            Err(_) => Err("the models folder did not answer in time".to_owned()),
        }
    }
}

#[cfg(test)]
#[path = "remove-tests.rs"]
mod tests;
