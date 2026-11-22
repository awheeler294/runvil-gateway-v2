//! A model's place on the computer (S-19.29), `GET /admin/model-path`
//! (S-19.30), and "Show in Explorer", `POST /admin/reveal` (S-19.31),
//! which opens the file manager there ([`opener`], S-19.32). Its routes
//! are in [`routes`].
//!
//! Every path is judged from its text before any file call: a path naming
//! another computer or a device (S-2.18) is refused, so the computer it
//! names is never contacted, and so is one in another app's private folder
//! (S-2.19). Links on the way are judged by their targets' text before
//! they are followed ([`followable`]), and where a place really leads is
//! checked again for a private folder. Nothing is written or deleted;
//! only the file manager is started.

pub(crate) mod opener;
mod routes;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::Library;
use super::disk::hf_cache::{newest_snapshot, versions};
use super::disk::links::{followable, plain};
use super::found::version;
use super::known::Known;
use crate::settings::is_network_path;
use crate::settings::protected::is_private;

/// A repo's or version's place (S-19.29).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    /// The place, as found.
    pub(crate) path: PathBuf,
    /// Whether it is a folder.
    pub(crate) folder: bool,
}

/// Why no place is given or opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Blocked {
    /// `path` blank, or no form given (S-19.31's 400).
    NoPathOrModel,
    /// Not a valid repo: the repo as given.
    BadRepo(String),
    /// Not a valid version: the version as given.
    BadVersion(String),
    /// Neither the repo's folder nor its cache folder exists.
    NoRepo,
    /// The version has no file on the computer: its repo and label.
    NoVersion(String, String),
    /// Another computer or a device (S-2.18).
    Network,
    /// Another app's private folder (S-2.19): the path.
    Private(PathBuf),
    /// Several listed models share the file.
    Several,
    /// No listed model has the file, or it is gone.
    NotFound,
    /// The file manager could not be started: why.
    CannotOpen(String),
    /// The disk work failed: why.
    Task(String),
}

/// `<org>/<repo>` and the label of `model` (`<org>/<repo>[:<label>]`),
/// each checked as S-19.28 checks it.
pub(crate) fn parsed(model: &str) -> Result<(String, Option<String>), Blocked> {
    let (repo, label) = match model.split_once(':') {
        Some((repo, label)) => (repo, Some(label)),
        None => (model, None),
    };
    if !super::remove::routes::valid_repo(repo) {
        return Err(Blocked::BadRepo(repo.to_owned()));
    }
    match label {
        Some(label) if !super::remove::routes::valid_version(label) => {
            Err(Blocked::BadVersion(label.to_owned()))
        }
        _ => Ok((repo.to_owned(), label.map(str::to_owned))),
    }
}

/// Whether `path` exists, reached only through links that may be followed.
fn exists(path: &Path) -> bool {
    followable(path) && path.exists()
}

/// Whether `path` is a folder, reached as [`exists`].
fn is_folder(path: &Path) -> bool {
    followable(path) && path.is_dir()
}

/// The place of `repo` (`org/repo` or `name`), or one `label` of it
/// (S-19.29), in `models_dir` and the Hugging Face cache `cache`.
pub(crate) fn place_of(
    models_dir: &Path,
    cache: Option<&Path>,
    repo: &str,
    label: Option<&str>,
) -> Result<Place, Blocked> {
    let parts: Vec<&str> = repo.split('/').collect();
    let repo_dir = parts
        .iter()
        .fold(models_dir.to_path_buf(), |dir, part| dir.join(part));
    let cache_dir = cache.map(|cache| cache.join(format!("models--{}", parts.join("--"))));
    if !exists(&repo_dir) && !cache_dir.as_deref().is_some_and(exists) {
        return Err(Blocked::NoRepo);
    }
    let place = match label {
        Some(label) => {
            let missing = || Blocked::NoVersion(repo.to_owned(), label.to_owned());
            let first = match repo.split_once('/') {
                Some((org, name)) => version(models_dir, cache, org, name, label)
                    .and_then(|found| found.files.into_iter().next())
                    .or_else(|| in_cache(cache, repo, label)),
                None => None,
            };
            Place {
                path: first.ok_or_else(missing)?,
                folder: false,
            }
        }
        None if is_folder(&repo_dir) => Place {
            path: repo_dir,
            folder: true,
        },
        None => {
            let cache_dir = cache_dir.ok_or(Blocked::NoRepo)?;
            Place {
                path: newest_snapshot(&cache_dir).unwrap_or(cache_dir),
                folder: true,
            }
        }
    };
    judged(&place.path)?;
    Ok(place)
}

/// The first file of the version `label` of `repo` in the cache, letter
/// case ignored.
fn in_cache(cache: Option<&Path>, repo: &str, label: &str) -> Option<PathBuf> {
    versions(cache?)
        .into_iter()
        .find(|found| {
            format!("{}/{}", found.org, found.repo).eq_ignore_ascii_case(repo)
                && found.label.eq_ignore_ascii_case(label)
        })
        .and_then(|found| found.files.into_iter().next())
}

/// An error unless `path` is on this computer and neither is, nor really
/// leads into, another app's private folder (S-2.18, S-2.19).
fn judged(path: &Path) -> Result<(), Blocked> {
    if is_network_path(&path.to_string_lossy()) {
        return Err(Blocked::Network);
    }
    let private = || Blocked::Private(path.to_path_buf());
    if is_private(path) || !followable(path) {
        return Err(private());
    }
    match std::fs::canonicalize(path) {
        Ok(real) if plain(&real).is_none_or(|real| is_private(&real)) => Err(private()),
        _ => Ok(()),
    }
}

/// `path` written for comparing: where it really leads when it exists and
/// may be followed, else made absolute; letter case ignored on Windows.
fn compared(path: &Path) -> String {
    let real = followable(path)
        .then(|| std::fs::canonicalize(path).ok())
        .flatten()
        .and_then(|real| plain(&real))
        .or_else(|| std::path::absolute(path).ok())
        .unwrap_or_else(|| path.to_path_buf());
    let text = real.to_string_lossy().into_owned();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

/// The file `path` names among the listed models `known` (not those found
/// in the Hugging Face cache), named `model` when given (S-19.31's checks,
/// in order): the file to open.
pub(super) fn by_file(
    known: &[Known],
    path: &str,
    model: Option<&str>,
) -> Result<PathBuf, Blocked> {
    if path.trim().is_empty() {
        return Err(Blocked::NoPathOrModel);
    }
    if is_network_path(path) {
        return Err(Blocked::Network);
    }
    let given = Path::new(path);
    if is_private(given) {
        return Err(Blocked::Private(given.to_path_buf()));
    }
    let wanted = compared(given);
    let mut matching = known.iter().filter_map(|listed| {
        let file = listed.files.as_ref()?.first()?;
        let named = model.is_none_or(|model| model == listed.name);
        (listed.added_by != "hf_cache" && named && compared(file) == wanted).then_some(file)
    });
    let file = matching.next().ok_or(Blocked::NotFound)?.clone();
    if matching.next().is_some() {
        return Err(Blocked::Several);
    }
    judged(&file)?;
    if !exists(&file) {
        return Err(Blocked::NotFound);
    }
    Ok(file)
}

/// What `POST /admin/reveal` was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Asked {
    /// By repo: `<org>/<repo>[:<label>]`.
    Repo(String),
    /// By file: the path, and the model's name when sent.
    File(String, Option<String>),
}

impl Library {
    /// The same library, opening the file manager with `opener` (test
    /// builds: a record, or one that fails).
    #[cfg(debug_assertions)]
    pub(crate) fn with_opener(mut self, opener: opener::Opener) -> Self {
        self.opener = opener;
        self
    }

    /// The place of `model` (S-19.29), read from the disk by the library's
    /// wait.
    pub(crate) async fn model_path(self: Arc<Self>, model: String) -> Result<Place, Blocked> {
        let (repo, label) = parsed(&model)?;
        let deadline = Instant::now() + self.wait;
        let library = Arc::clone(&self);
        let work = tokio::task::spawn_blocking(move || {
            place_of(
                &library.models_dir,
                library.sources.cache.as_deref(),
                &repo,
                label.as_deref(),
            )
        });
        finished(work, deadline).await
    }

    /// Opens the file manager at what `asked` names (S-19.31): the place
    /// opened.
    pub(crate) async fn reveal(self: Arc<Self>, asked: Asked) -> Result<PathBuf, Blocked> {
        let deadline = Instant::now() + self.wait;
        let listed = match &asked {
            Asked::Repo(model) => {
                parsed(model)?;
                Vec::new()
            }
            Asked::File(path, _) => {
                // The text checks come before the disk is read.
                if path.trim().is_empty() {
                    return Err(Blocked::NoPathOrModel);
                }
                if is_network_path(path) {
                    return Err(Blocked::Network);
                }
                if is_private(Path::new(path)) {
                    return Err(Blocked::Private(PathBuf::from(path)));
                }
                self.current(deadline).await.map_err(Blocked::Task)?
            }
        };
        let library = Arc::clone(&self);
        let work = tokio::task::spawn_blocking(move || {
            let place = match &asked {
                Asked::Repo(model) => {
                    let (repo, label) = parsed(model)?;
                    place_of(
                        &library.models_dir,
                        library.sources.cache.as_deref(),
                        &repo,
                        label.as_deref(),
                    )?
                }
                Asked::File(path, model) => Place {
                    path: by_file(&listed, path, model.as_deref())?,
                    folder: false,
                },
            };
            // An answer already given up on opens nothing late.
            if Instant::now() >= deadline {
                return Err(Blocked::Task("the disk did not answer in time".to_owned()));
            }
            library
                .opener
                .open(&place.path, place.folder)
                .map_err(Blocked::CannotOpen)?;
            Ok(place.path)
        });
        finished(work, deadline).await
    }
}

/// `work`'s result, unless it stops or the disk does not answer by
/// `deadline`.
async fn finished<T>(
    work: tokio::task::JoinHandle<Result<T, Blocked>>,
    deadline: Instant,
) -> Result<T, Blocked> {
    match tokio::time::timeout(super::left(deadline), work).await {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => Err(Blocked::Task(format!("the disk work stopped: {error}"))),
        Err(_) => Err(Blocked::Task("the disk did not answer in time".to_owned())),
    }
}

#[cfg(test)]
#[path = "reveal-tests.rs"]
mod tests;
