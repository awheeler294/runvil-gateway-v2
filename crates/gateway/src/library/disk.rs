//! The models found on disk (S-19.1 to S-19.3), kept between updates
//! (S-19.2).
//!
//! The places, in S-19.1's order: the downloads in the models folder
//! ([`super::found`], S-19.7), then the Hugging Face cache ([`hf_cache`],
//! S-19.6). Other apps' folders, the remembered download folders, scan
//! folders and files put into the models folder by hand come in later parts
//! of feature 22 (PLAN-22.md).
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

pub(crate) mod hf_cache;
pub(crate) mod links;

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use std::collections::HashSet;

use super::known::{Known, normalised};
use crate::llama::models::{Models, Unload};
use crate::settings::LocalModel;
use hf_cache::CacheVersion;

/// The models found on disk, kept between updates.
#[derive(Debug, Default)]
pub(super) struct Disk {
    /// The models found on disk at the last update, in the library's order.
    found: Mutex<Vec<Known>>,
    /// Held for the whole of an update, so one runs at a time.
    updating: Mutex<()>,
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

/// Every model found on disk now, in S-19.1's order, before S-19.3: the
/// downloads in `models_dir`, then the versions in the Hugging Face cache
/// `hf_cache` when given.
pub(super) fn found(models_dir: &Path, hf_cache: Option<&Path>) -> Vec<Known> {
    let mut found: Vec<Known> = super::found::downloads(models_dir)
        .iter()
        .map(super::known::download)
        .collect();
    if let Some(cache) = hf_cache {
        found.extend(hf_cache::versions(cache).iter().map(cached));
    }
    found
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
    let mut files: HashSet<String> = entries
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
        .map(|file| normalised(file))
        .collect();
    let mut kept = Vec::new();
    for model in found {
        let by_source = model.repo.is_some() || model.added_by == "hf_cache";
        let taken = names.contains(&model.name)
            || (by_source
                && local_models
                    .iter()
                    .any(|entry| entry.source.eq_ignore_ascii_case(&model.name)))
            || first_file(&model).is_some_and(|file| files.contains(&file));
        if taken {
            continue;
        }
        names.insert(model.name.clone());
        files.extend(first_file(&model));
        kept.push(model);
    }
    kept
}

impl Disk {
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
        for gone in before {
            if !now.contains(&gone.name) && stays(&gone.name, models) {
                found.push(gone);
            }
        }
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
