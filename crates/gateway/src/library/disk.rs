//! The models found on disk (S-19.1 to S-19.3), kept between updates
//! (S-19.2).
//!
//! The places, in S-19.1's order: the downloads in the models folder
//! ([`super::found`], S-19.7) and the files put into it by hand
//! ([`models_folder`], S-19.8, with S-19.9's [`folder`] rules), then the
//! Hugging Face cache in use ([`hf_cache`], S-19.6) and the default cache
//! when another is set (S-19.40), then other apps' folders ([`others`]:
//! LM Studio's, Ollama's and Hermes', S-19.10 to S-19.13). Hidden models are
//! left out ([`hidden`], S-19.5), then the scan folders ([`scan`], S-19.15 to
//! S-19.17), each looked at for at most 5 seconds ([`scan_looks`], S-19.41);
//! the remembered download folders come later (S-19.19). Two Ollama tags
//! sharing one file are two models (S-19.1).
//!
//! S-19.3: a model found on disk is not added when a model of its name is
//! already known (a `[[local_model]]` entry, then an earlier place), when
//! an entry already runs its file (same path, letter case ignored on
//! Windows), or, for a version found by its repo name, when an entry's
//! `source` is that reference (letter case ignored). S-19.1: a file found a
//! second time is listed only where it was found first. A model's file is
//! its first model file; a projector two versions share is no reason.
//!
//! S-19.2: one update runs at a time ([`Disk::update`]). A model found for
//! the first time is added; one no longer found is unloaded and removed
//! once it answers nothing. Until then it stays, and a later update looks
//! again; a model loading stays the same way (OVERNIGHT-DECISIONS.md,
//! proposed).

pub(crate) mod folder;
pub(crate) mod hermes;
pub(crate) mod hf_cache;
pub(crate) mod hidden;
pub(crate) mod links;
pub(crate) mod lmstudio;
pub(crate) mod models_folder;
pub(crate) mod ollama;
pub(crate) mod others;
pub(crate) mod scan;
pub(crate) mod scan_live;
pub(crate) mod scan_looks;
pub(crate) mod scan_report;
pub(crate) mod scan_status;

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::known::{Known, normalised};
use crate::downloads::Jobs;
use crate::llama::models::{Models, Unload};
use crate::settings::LocalModel;
use hf_cache::CacheVersion;
use hidden::{Candidate, Check, Hidden};

/// The models found on disk, kept between updates.
#[derive(Debug, Default)]
pub(super) struct Disk {
    /// The models found on disk at the last update, in the library's order.
    found: Mutex<Vec<Known>>,
    /// Held for the whole of an update, so one runs at a time.
    updating: Mutex<()>,
    /// Whether the last update kept a model no longer found, because it
    /// still answers or loads (S-19.2).
    lingering: Mutex<bool>,
}

/// `mutex`'s value, also after a panic elsewhere.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A version in the Hugging Face cache as the library knows it (S-19.14).
pub(super) fn cached(version: &CacheVersion) -> Known {
    Known {
        name: version.name(),
        title: version.repo.clone(),
        author: version.org.clone(),
        quant: version.label.clone(),
        // `repo` is only for a download (S-19.14).
        repo: None,
        source_quant: Some(version.label.clone()),
        files: Some(version.all_files()),
        size: version.size,
        location: Some("hf_cache"),
        removable: false,
        added_by: "hf_cache",
        vision: version.projector.is_some(),
        context: None,
        ollama: None,
        link_folder: None,
        scan_folder: None,
    }
}

/// `known`'s file: its first model file, written one way (S-19.1, S-19.3).
fn first_file(known: &Known) -> Option<String> {
    known
        .files
        .as_ref()
        .and_then(|files| files.first())
        .map(|file| normalised(file))
}

/// Where models are looked for besides the models folder, and which are
/// hidden.
#[derive(Debug, Clone, Default)]
pub(crate) struct Sources {
    /// The Hugging Face cache in use (S-2.17), only ever read; none read
    /// when it is refused (S-2.18, S-2.19).
    pub(crate) cache: Option<PathBuf>,
    /// The other Hugging Face caches S-19.40 lists, after it: the default
    /// cache when another is set.
    pub(crate) other_caches: Vec<PathBuf>,
    /// The hidden models (S-19.5).
    pub(crate) hidden: Hidden,
    /// The download manager's jobs, asked which repos are being written.
    pub(crate) jobs: Option<Jobs>,
    /// Other apps' folders (S-19.10, S-19.11, S-19.13), only ever read.
    pub(crate) apps: others::OtherApps,
    /// The scan folders (S-19.15), only ever read. The library keeps its
    /// own in effect ([`scan_live::InEffect`]) and fills this in for each
    /// look ([`super::Library::sources`]).
    pub(crate) scan: Vec<scan::ScanDir>,
    /// The scan folders' looks, each waited for only so long, with what
    /// each folder's last look found (S-19.41); shared by every copy.
    pub(crate) looks: Arc<scan_looks::Looks>,
}

impl Sources {
    /// The repos a download job is writing now (`org/repo`, lower case).
    fn writing(&self) -> HashSet<String> {
        self.jobs
            .iter()
            .flat_map(Jobs::active)
            .map(|job| job.parsed.repo_name().to_lowercase())
            .collect()
    }
}

/// Whether `model`, found by its repo `org/repo` when `repo` is given, is
/// hidden (S-19.5).
fn hides(
    check: &mut Check<'_>,
    known: &Known,
    repo: Option<&str>,
    snapshot: Option<&Path>,
) -> bool {
    let file = known.files.as_ref().and_then(|files| files.first());
    check.hides(Candidate {
        name: &known.name,
        repo,
        file: file.map(PathBuf::as_path),
        snapshot,
    })
}

/// Every model found on disk now, in S-19.1's order, before S-19.3, hidden
/// models left out (S-19.5): the downloads in `models_dir` (S-19.7) and the
/// files put into it by hand (S-19.8), then the versions in the Hugging Face
/// cache in use and the other caches (S-19.6, S-19.40).
pub(super) fn found(models_dir: &Path, sources: &Sources) -> Vec<Known> {
    let mut check = Check::new(&sources.hidden);
    let mut found = Vec::new();
    let writing = sources.writing();
    for version in super::found::downloads_except(models_dir, sources.cache.as_deref(), &writing) {
        let known = super::known::download(&version);
        let repo = format!("{}/{}", version.org, version.repo);
        if !hides(&mut check, &known, Some(&repo), None) {
            found.push(known);
        }
    }
    for model in models_folder::hand_put(models_dir) {
        let known = super::known::hand_put(&model);
        if !hides(&mut check, &known, None, None) {
            found.push(known);
        }
    }
    for cache in sources.cache.iter().chain(&sources.other_caches) {
        for version in hf_cache::versions(cache) {
            let known = cached(&version);
            let repo = format!("{}/{}", version.org, version.repo);
            if !hides(&mut check, &known, Some(&repo), Some(&version.snapshot)) {
                found.push(known);
            }
        }
    }
    for known in others::found(&sources.apps) {
        let repo = known.ollama.as_ref().map(|tag| tag.repo.clone());
        if !hides(&mut check, &known, repo.as_deref(), None) {
            found.push(known);
        }
    }
    for model in sources
        .looks
        .found(&sources.scan, models_dir, &sources.apps.links)
    {
        let (repo, snapshot) = (model.repo.as_deref(), model.snapshot.as_deref());
        if !hides(&mut check, &model.known, repo, snapshot) {
            found.push(model.known);
        }
    }
    found
}

/// Marks not removable each model of `listed` (the `[[local_model]]`
/// entries naming a download included) with a file in a place Remove from
/// disk never deletes from, inside the models folder (S-19.26).
pub(super) fn keep_held(models_dir: &Path, sources: &Sources, listed: &mut [Known]) {
    let kept = super::remove::kept::Kept::new(models_dir, sources);
    if kept.is_empty() {
        return;
    }
    for known in listed.iter_mut().filter(|known| known.removable) {
        if known
            .files
            .iter()
            .flatten()
            .any(|file| kept.holding(file).is_some())
        {
            known.removable = false;
        }
    }
}

impl super::Library {
    /// The same library, also listing the models in the Hugging Face cache
    /// `hf_cache` (S-19.6), unless S-2.18 or S-2.19 refuse it (the
    /// system's variables read through `var`): then it is never read.
    #[must_use]
    pub(crate) fn with_hf_cache(
        mut self,
        hf_cache: PathBuf,
        var: &dyn Fn(&str) -> Option<OsString>,
    ) -> Self {
        if hf_cache::readable(&hf_cache, var) {
            self.sources.cache = Some(hf_cache);
        } else {
            tracing::warn!(
                "the Hugging Face cache {} is a network path or in a protected folder; it is never read",
                hf_cache.display()
            );
        }
        self
    }

    /// The same library, also listing, read only, the models in the
    /// default Hugging Face cache `default` (`<home>/.cache/huggingface/hub`)
    /// when it is not the cache in use (S-19.40), unless S-2.18 or S-2.19
    /// refuse it.
    #[must_use]
    pub(crate) fn with_default_hf_cache(
        mut self,
        default: PathBuf,
        var: &dyn Fn(&str) -> Option<OsString>,
    ) -> Self {
        let in_use = self.sources.cache.as_deref().map(normalised);
        if in_use.as_deref() != Some(normalised(&default).as_str())
            && hf_cache::readable(&default, var)
        {
            self.sources.other_caches.push(default);
        }
        self
    }

    /// The same library, hiding the embedding model `embedding_model` in
    /// use (`[local] embedding_model`) and its GGUF repo too (S-19.5).
    #[must_use]
    pub(crate) fn with_embedding_model(mut self, embedding_model: Option<&str>) -> Self {
        self.sources.hidden = Hidden::new(embedding_model);
        self
    }

    /// The same library, also listing, read only, the models in other apps'
    /// folders `apps`: LM Studio's, Ollama's and Hermes' (S-19.10, S-19.11,
    /// S-19.13).
    #[must_use]
    pub(crate) fn with_other_apps(mut self, apps: others::OtherApps) -> Self {
        self.sources.apps = apps;
        self
    }

    /// The same library, also listing, read only, the models in the scan
    /// folders `dirs` (S-19.15, S-19.17), after every other place.
    #[must_use]
    pub(crate) fn with_scan_dirs(mut self, dirs: Vec<scan::ScanDir>) -> Self {
        self.scan = scan_live::InEffect::new(dirs);
        self
    }

    /// The scan folders in use (S-19.15): `[local] scan_dirs` in effect,
    /// then each `--scan-dir` folder accepted at start-up not already
    /// among them (S-1.5).
    pub(crate) fn scan_dirs(&self) -> Arc<Vec<scan::ScanDir>> {
        self.scan.all()
    }

    /// The same library, asking the download manager's `jobs` which repos
    /// are being written: their folders list no version without a record
    /// (S-19.7; a download writes its record last, S-18.6).
    #[must_use]
    pub(crate) fn with_jobs(mut self, jobs: Jobs) -> Self {
        self.sources.jobs = Some(jobs);
        self
    }
}

/// The models of `found` (in S-19.1's order) that are added after the
/// `[[local_model]]` entries `entries` (written as `local_models`), by
/// S-19.3's and S-19.1's rules.
pub(super) fn listed(
    entries: &[Known],
    local_models: &[LocalModel],
    found: Vec<Known>,
) -> Vec<Known> {
    let mut names: HashSet<String> = entries.iter().map(|entry| entry.name.clone()).collect();
    // An entry runs its model files; a projector it shares is no reason.
    // Each file is kept with whether an Ollama tag was found with it first:
    // two Ollama tags sharing one file are two models (S-19.1).
    let mut files: HashMap<String, bool> = entries
        .iter()
        .flat_map(|entry| {
            let all = entry.files.as_deref().unwrap_or_default();
            let models = if entry.vision {
                all.len().saturating_sub(1)
            } else {
                all.len()
            };
            all.iter().take(models)
        })
        .map(|file| (normalised(file), false))
        .collect();
    let mut kept = Vec::new();
    for model in found {
        let by_source = model.repo.is_some() || model.added_by == "hf_cache";
        let is_tag = model.ollama.is_some();
        let taken = names.contains(&model.name)
            || (by_source
                && local_models
                    .iter()
                    .any(|entry| entry.source.eq_ignore_ascii_case(&model.name)))
            || first_file(&model)
                .and_then(|file| files.get(&file))
                .is_some_and(|first_a_tag| !(is_tag && *first_a_tag));
        if taken {
            continue;
        }
        names.insert(model.name.clone());
        if let Some(file) = first_file(&model) {
            files.entry(file).or_insert(is_tag);
        }
        kept.push(model);
    }
    kept
}

impl Disk {
    /// Whether the last update kept a model no longer found on disk, which
    /// a later update removes once it answers nothing (S-19.2).
    pub(super) fn lingering(&self) -> bool {
        *locked(&self.lingering)
    }

    /// Brings the models found on disk up to date (S-19.2), one update at a
    /// time: `scan` gives the `[[local_model]]` entries and the models
    /// found now (S-19.3 applied). Every local model after the update, also
    /// given to `publish` before the next update may begin, so an older
    /// list never follows a newer one.
    pub(super) fn update(
        &self,
        scan: impl FnOnce() -> (Vec<Known>, Vec<Known>),
        models: &Models,
        publish: impl FnOnce(&[Known]),
    ) -> Vec<Known> {
        let _one = locked(&self.updating);
        let (mut list, mut found) = scan();
        let now: HashSet<String> = found.iter().map(|model| model.name.clone()).collect();
        let before = std::mem::take(&mut *locked(&self.found));
        let mut lingering = false;
        for gone in before {
            if !now.contains(&gone.name) && stays(&gone.name, models) {
                found.push(gone);
                lingering = true;
            }
        }
        *locked(&self.lingering) = lingering;
        locked(&self.found).clone_from(&found);
        list.extend(found);
        publish(&list);
        list
    }
}

/// Whether the model `name`, no longer found on disk, stays for now
/// (S-19.2): while it answers a request or is loading. Otherwise it is
/// unloaded (not forced) in the same step as that check, under the states'
/// lock, so a load or reload beginning meanwhile is never cancelled, and its
/// model server is stopped here.
fn stays(name: &str, models: &Models) -> bool {
    match models.unload_if_idle(name) {
        None => true,
        Some(Unload::Stop(server) | Unload::Cancel(Some(server))) => {
            tracing::info!("model \"{name}\" is no longer on disk; unloading it");
            server.stop();
            false
        }
        Some(Unload::Busy(_) | Unload::Cancel(None) | Unload::Nothing) => false,
    }
}

#[cfg(test)]
#[path = "disk-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "disk/sources-tests.rs"]
mod sources_tests;
