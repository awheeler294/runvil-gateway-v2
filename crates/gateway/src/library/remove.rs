//! Remove from disk (S-19.24 to S-19.26), `POST /admin/library/remove`,
//! and what it would free (S-19.28), `POST /admin/library/remove-preview`.
//! Its routes are in [`routes`]; the deleting itself in [`erase`].
//!
//! A version the Gateway downloaded into its models folder, and a GGUF file
//! put into it by hand with its projector (S-19.43), are removable
//! (`removable` in the library, S-19.14): their files and download record
//! are the targets. Every other kind is refused with its own words
//! (S-19.24): a file a `[[local_model]]` entry names by its path (also
//! reached another way), the Hugging Face cache, another app's folders, a
//! scan folder; so is a target sitting in one of those places inside the
//! models folder ([`kept`], S-19.26). A model is named by its exact name or
//! its location code (S-3.11), never by a public name. Before anything is
//! unloaded or deleted, every target that exists must sit (its folders
//! resolved, a link at its end taken as the link) in the resolved models
//! folder; then each is deleted through [`erase`], which checks again on
//! the very file it deletes and never follows a link at the end (S-19.26).
//! A target another listed model also uses, compared where each really
//! leads, is kept and not counted (S-19.25); a link, or a file another
//! name keeps, frees nothing. Empty folders are left.

pub(crate) mod erase;
pub(in crate::library) mod kept;
pub(in crate::library) mod routes;

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::Library;
use super::disk::Sources;
use super::found::record_file;
use super::hide::is_location;
use super::known::{self, Known};
use crate::download::fetch::part_path;
use crate::download::pick::parse_source;
use erase::{Refused, compared, delete_inside, is_inside, located, measure_inside, resolved};
use kept::Kept;

/// Why a model is not removed, nothing deleted (S-19.24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// No model has that name.
    NotFound,
    /// The model has no files on disk.
    NotOnDisk(String),
    /// A file a `[[local_model]]` entry names by its path (S-19.26).
    SetByPath(String),
    /// Another app's: LM Studio's, Ollama's or Hermes' (S-19.26).
    OtherApp(String, &'static str),
    /// In a folder the owner chose (a scan folder), never deleted from
    /// (S-19.26).
    ChosenFolder(String),
    /// In the Hugging Face cache, which is never written (S-19.24).
    InHfCache(String),
    /// A kind of model Remove from disk does not know: never deleted.
    NotRemovable(String),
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

/// Where the model files of the `[[local_model]]` entries of `known` that
/// name a file by its path really lead (S-19.26).
fn set_by_path(known: &[Known]) -> HashSet<String> {
    known
        .iter()
        .filter(|model| model.added_by == "config" && model.repo.is_none())
        .flat_map(model_files)
        .filter_map(|file| resolved(file).ok())
        .map(|real| compared(&real))
        .collect()
}

/// `known`'s model files: its files without its projector.
fn model_files(known: &Known) -> &[PathBuf] {
    let all = known.files.as_deref().unwrap_or_default();
    let models = if known.vision {
        all.len().saturating_sub(1)
    } else {
        all.len()
    };
    all.get(..models).unwrap_or_default()
}

/// Whether `known`, whose targets are `targets`, may be removed at all
/// (S-19.24, S-19.26, S-19.43), with the places `kept` keeps and the files
/// `entries` the `[[local_model]]` entries name by their path.
fn removable(
    known: &Known,
    targets: &[PathBuf],
    kept: &Kept,
    entries: &HashSet<String>,
) -> Result<(), Refusal> {
    let name = || known.name.clone();
    if known.files.is_none() {
        return Err(Refusal::NotOnDisk(name()));
    }
    match (known.added_by, known.location) {
        // A cache version, or a download (an entry's included) with a file
        // in the cache: S-19.24's cache text comes first.
        ("hf_cache", _) | (_, Some("hf_cache")) => return Err(Refusal::InHfCache(name())),
        // An entry is removable only as a download it names (S-19.24).
        ("config", _) if known.repo.is_none() => return Err(Refusal::SetByPath(name())),
        ("lmstudio", _) => return Err(Refusal::OtherApp(name(), "LM Studio")),
        ("ollama", _) => return Err(Refusal::OtherApp(name(), "Ollama")),
        ("hermes", _) => return Err(Refusal::OtherApp(name(), "Hermes")),
        ("scan_folder", _) => return Err(Refusal::ChosenFolder(name())),
        // The kinds Remove from disk deletes, checked below.
        ("config" | "download" | "models_folder", _) => {}
        // Any other kind (a later one) is never deleted here.
        _ => return Err(Refusal::NotRemovable(name())),
    }
    // Its model file is one an entry names by its path, reached another way.
    if model_files(known)
        .iter()
        .filter_map(|file| resolved(file).ok())
        .any(|real| entries.contains(&compared(&real)))
    {
        return Err(Refusal::SetByPath(name()));
    }
    if let Some(owner) = targets.iter().find_map(|target| kept.holding(target)) {
        return Err(owner.refusal(name()));
    }
    if known.removable {
        Ok(())
    } else {
        Err(Refusal::NotRemovable(name()))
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

/// The model named exactly `name` in `known`, checked for removal with the
/// places `kept` keeps: its targets and the resolved models folder.
fn plan_of(
    models_dir: &Path,
    kept: &Kept,
    known: &[Known],
    name: &str,
) -> Result<(Vec<PathBuf>, PathBuf), Refusal> {
    let model = known
        .iter()
        .find(|model| model.name == name)
        .ok_or_else(|| Refusal::NotOnDisk(name.to_owned()))?;
    let targets = targets(models_dir, model);
    removable(model, &targets, kept, &set_by_path(known))?;
    let folder = checked(models_dir, &targets)?;
    Ok((targets, folder))
}

/// The check made again on each file where it is opened for deleting
/// (S-19.26): whether its resolved path sits in a place `kept` keeps, or is
/// a file a `[[local_model]]` entry names by its path (`entries`).
fn keeper<'a>(kept: &'a Kept, entries: &'a HashSet<String>) -> impl Fn(&Path) -> bool + 'a {
    move |real: &Path| kept.holds(real).is_some() || entries.contains(&compared(real))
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
    let kept = Kept::new(models_dir, sources);
    let (targets, folder) = plan_of(models_dir, &kept, &known, name).map_err(Failure::Refused)?;
    let shared = used_by_others(&known, |model| model.name == name);
    let entries = set_by_path(&known);
    let keep = keeper(&kept, &entries);
    let mut freed = 0u64;
    for target in &targets {
        if let Ok(real) = resolved(target)
            && shared.contains(&compared(&real))
        {
            tracing::info!("kept {}: another model uses it", target.display());
            continue;
        }
        match delete_inside(&folder, &keep, target) {
            Ok(size) => freed = freed.saturating_add(size.unwrap_or(0)),
            Err(Refused::Outside(real)) => return Err(Failure::Refused(Refusal::Outside(real))),
            // The disk changed since the check: a kept place, else a file an
            // entry names.
            Err(Refused::Kept(real)) => {
                let refusal = match kept.holds(&real) {
                    Some(owner) => owner.refusal(name.to_owned()),
                    None => Refusal::SetByPath(name.to_owned()),
                };
                return Err(Failure::Refused(refusal));
            }
            Err(Refused::Failed(path, error)) => return Err(Failure::Delete(path, error)),
        }
        // Its unfinished copy too; errors on that are ignored (S-19.24).
        if let Err(refused) = delete_inside(&folder, &keep, &part_path(target)) {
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
    sources: &Sources,
    known: &[Known],
    repo: &str,
    version: Option<&str>,
) -> u64 {
    let kept = Kept::new(models_dir, sources);
    let entries = set_by_path(known);
    let keep = keeper(&kept, &entries);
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
        let Ok((targets, folder)) = plan_of(models_dir, &kept, known, &model.name) else {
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
                && let Ok(Some(size)) = measure_inside(&folder, &keep, &target)
            {
                total = total.saturating_add(size);
            }
        }
    }
    total
}

impl Library {
    /// The model `given` names (its exact name, or the location code of a
    /// model named by its location, S-3.11, S-19.43; never a public name),
    /// checked for Remove from disk before anything is unloaded (S-19.24);
    /// or why the disk could not be read.
    pub(crate) async fn removal(
        self: Arc<Self>,
        given: &str,
    ) -> Result<Result<Plan, Refusal>, String> {
        let deadline = Instant::now() + self.wait;
        let known = self.current(deadline).await?;
        let by_code = |model: &&Known| {
            is_location(&model.name) && self.codes.code(&model.name).as_deref() == Some(given)
        };
        let found = known
            .iter()
            .find(|model| model.name == given)
            .or_else(|| known.iter().find(by_code))
            .cloned();
        let Some(model) = found else {
            return Ok(Err(Refusal::NotFound));
        };
        let library = Arc::clone(&self);
        let name = model.name.clone();
        let checked = tokio::task::spawn_blocking(move || {
            let kept = Kept::new(&library.models_dir, &library.sources());
            plan_of(&library.models_dir, &kept, &known, &name).map(|_| ())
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
    /// thread of its own holding `holds` (loads and downloads held back)
    /// until it ends, also when the request goes away: the bytes freed. Not
    /// limited in time: an answer before the deleting ends would not be
    /// true.
    pub(crate) async fn remove<H: Send + 'static>(
        self: Arc<Self>,
        name: String,
        holds: H,
    ) -> Result<u64, Failure> {
        self.remove_held(name, holds, || ()).await
    }

    /// [`Self::remove`], the disk work first waiting for `gate`.
    #[cfg(test)]
    pub(crate) async fn remove_paused<H: Send + 'static>(
        self: Arc<Self>,
        name: String,
        holds: H,
        gate: std::sync::mpsc::Receiver<()>,
    ) -> Result<u64, Failure> {
        self.remove_held(name, holds, move || {
            let _ = gate.recv();
        })
        .await
    }

    /// [`Self::remove`], `before` run first on the disk work's thread.
    async fn remove_held<H: Send + 'static>(
        self: Arc<Self>,
        name: String,
        holds: H,
        before: impl FnOnce() + Send + 'static,
    ) -> Result<u64, Failure> {
        let library = Arc::clone(&self);
        tokio::task::spawn_blocking(move || {
            // Held until the disk work ends, whatever became of the request.
            let _holds = holds;
            before();
            remove_now(
                &library.models_dir,
                &library.sources(),
                &library.local_models(),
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
            would_free(
                &library.models_dir,
                &library.sources(),
                &known,
                &repo,
                version.as_deref(),
            )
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
