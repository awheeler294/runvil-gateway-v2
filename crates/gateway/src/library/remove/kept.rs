//! The places Remove from disk never deletes from (S-19.26), as they sit on
//! the disk: the Hugging Face caches, LM Studio's, Ollama's and Hermes'
//! folders, and the scan folders. A version or file the models folder lists
//! is still kept when it sits inside one of them (a scan folder or another
//! app's folder placed inside the models folder): its row reads
//! `removable: false` and Remove from disk refuses it with that place's
//! words. A place that holds the models folder (or is it) keeps nothing of
//! it, as the scan folders' walk skips the models folder (S-19.17).
//!
//! Each place is judged as the library reads it ([`existing`]: its links
//! judged by their target's text first, never the Gateway's own link
//! folder) and compared where it really leads; a file is compared where it
//! sits, its own name as it is ([`located`]), as only a link is deleted.

use std::path::{Path, PathBuf};

use super::Refusal;
use super::erase::{compared, is_inside, located};
use crate::library::disk::Sources;
use crate::library::disk::lmstudio::downloads_folder;
use crate::library::disk::others::existing;

/// Whose a kept place is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    /// A Hugging Face cache.
    HfCache,
    /// Another app: `LM Studio`, `Ollama` or `Hermes`.
    App(&'static str),
    /// A folder the owner chose (a scan folder).
    Chosen,
}

impl Owner {
    /// S-19.24's refusal for the model `name` in a place of this owner.
    pub(crate) fn refusal(self, name: String) -> Refusal {
        match self {
            Self::HfCache => Refusal::InHfCache(name),
            Self::App(app) => Refusal::OtherApp(name, app),
            Self::Chosen => Refusal::ChosenFolder(name),
        }
    }
}

/// The kept places `sources` names, as written, with their owners.
pub(crate) fn written(sources: &Sources) -> [(Vec<PathBuf>, Owner); 5] {
    let apps = &sources.apps;
    let mut lm_studio: Vec<PathBuf> = apps
        .lm_studio_settings
        .iter()
        .filter_map(|settings| downloads_folder(settings))
        .collect();
    lm_studio.extend(apps.lm_studio.iter().cloned());
    let caches: Vec<PathBuf> = sources
        .cache
        .iter()
        .chain(&sources.other_caches)
        .cloned()
        .collect();
    let scan: Vec<PathBuf> = sources.scan.iter().map(|dir| dir.path.clone()).collect();
    [
        (caches, Owner::HfCache),
        (lm_studio, Owner::App("LM Studio")),
        (apps.ollama.clone(), Owner::App("Ollama")),
        (apps.hermes.clone(), Owner::App("Hermes")),
        (scan, Owner::Chosen),
    ]
}

/// The kept places that do not hold the models folder, resolved.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    places: Vec<(PathBuf, Owner)>,
}

impl Kept {
    /// The places `sources` names, beside the models folder `models_dir`;
    /// none when the models folder does not exist (nothing is removed then).
    pub(crate) fn new(models_dir: &Path, sources: &Sources) -> Self {
        let Ok(models) = std::fs::canonicalize(models_dir) else {
            return Self::default();
        };
        let mut kept = Self::all(sources);
        kept.places
            .retain(|(real, _)| compared(real) != compared(&models) && !is_inside(real, &models));
        kept
    }

    /// Every place `sources` names, resolved, also one that is or holds a
    /// given folder: Clear refuses such a folder whole (S-19.38).
    pub(crate) fn all(sources: &Sources) -> Self {
        let apps = &sources.apps;
        let places = written(sources)
            .into_iter()
            .flat_map(|(folders, owner)| {
                existing(&folders, &apps.links)
                    .into_iter()
                    .filter_map(|folder| std::fs::canonicalize(folder).ok())
                    .map(move |real| (real, owner))
            })
            .collect();
        Self { places }
    }

    /// The owner of the kept place that is the resolved `real` or holds it.
    pub(crate) fn at_or_holding(&self, real: &Path) -> Option<Owner> {
        self.places
            .iter()
            .find(|(folder, _)| compared(folder) == compared(real) || is_inside(folder, real))
            .map(|(_, owner)| *owner)
    }

    /// Whether no place is kept.
    pub(crate) fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    /// The owner of the kept place the file `file` sits in, if any.
    pub(crate) fn holding(&self, file: &Path) -> Option<Owner> {
        if self.places.is_empty() {
            return None;
        }
        self.holds(&located(file).ok()?)
    }

    /// The owner of the kept place the resolved path `real` is inside, if
    /// any: asked again where a file is opened for deleting.
    pub(crate) fn holds(&self, real: &Path) -> Option<Owner> {
        self.places
            .iter()
            .find(|(folder, _)| is_inside(folder, real))
            .map(|(_, owner)| *owner)
    }
}

#[cfg(test)]
#[path = "kept-tests.rs"]
mod tests;
