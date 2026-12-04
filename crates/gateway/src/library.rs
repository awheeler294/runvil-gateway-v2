//! Every local model on the computer, `GET /admin/library` (S-9.7), one
//! model's details, `GET /admin/model-info?model=` (S-9.17), and its
//! built-in chat template ([`template`], S-9.19). Its routes are in
//! [`routes`].
//!
//! The library is the `[[local_model]]` entries, in the file's order,
//! then the models found on disk ([`disk`]): the versions the Gateway
//! downloaded into its models folder ([`found`], S-19.7) and the files put
//! into it by hand (S-19.8), then those in the Hugging Face caches (S-19.6,
//! S-19.40), then LM Studio's, Ollama's and Hermes' (S-19.10 to S-19.13),
//! each listed once (S-19.3, [`known`]), hidden models left out (S-19.5);
//! the scan folders' models come last (S-19.15 to S-19.17). The models found
//! on disk are kept between updates (S-19.2); each call brings them up to
//! date with the disk first, as do start-up and a finished download.
//!
//! A model's details read its first file's GGUF header ([`gguf`], S-9.16,
//! [`facts`]), remembered while the file's size and modification time stay
//! the same. Every disk read runs on its own, one at a time per subject
//! ([`shared`]), and a request waits at most [`WAIT`] in all: past it, the
//! library answers with the last list it read (or the settings' models,
//! not looked for on disk) and the details without the header. Work that
//! fails answers 500 `blocking_task_failed`. Programs holding the key see
//! no paths ([`hide`], S-3.9).
//!
//! Remove from disk and what it would free (S-19.24 to S-19.28) are in
//! [`remove`]; a model's place and "Show in Explorer" (S-19.29 to S-19.32) in
//! [`reveal`]; the always empty unused companion files (S-19.27) beside the
//! library's own routes; the folder browser and suggested folders (S-19.20
//! to S-19.23) in [`browse`] and `suggested`; cache sizes (S-19.33 to
//! S-19.37) in [`caches`].

pub(crate) mod browse;
pub(crate) mod caches;
mod context_note;
pub(crate) mod disk;
pub(crate) mod facts;
pub(crate) mod forgiving;
pub(crate) mod found;
pub(crate) mod gguf;
pub(crate) mod hide;
mod known;
mod load_settings;
pub(crate) mod names;
pub(crate) mod remove;
mod repo;
pub(crate) mod reveal;
mod routes;
pub(crate) mod shared;
mod suggested;
pub(crate) mod target;
mod template;
pub(crate) mod validate;

pub(crate) use context_note::{FOUND_CONTEXT, short_context_note};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime};

use schemars::JsonSchema;
use serde::Serialize;

use crate::llama::models::{Models, State};
use crate::settings::LocalModel;
use crate::settings::alias::Alias;
use gguf::Header;
use hide::{Codes, hide_paths, is_location, public_name};
use known::{Known, file_title};
use load_settings::LoadSettings;
use shared::{Outcome, Shared};

/// How long a request waits for the disk, in all.
pub(crate) const WAIT: Duration = Duration::from_secs(10);

/// The most headers remembered.
const REMEMBERED: usize = 256;

/// One row of `GET /admin/library` (S-9.7), in its order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the fields are the route's JSON fields (S-9.7)"
)]
#[schemars(rename = "LibraryModel")]
pub(crate) struct Row {
    name: String,
    title: String,
    author: String,
    quant: String,
    repo: Option<String>,
    downloaded: bool,
    size_bytes: u64,
    location: Option<&'static str>,
    removable: bool,
    files: Option<Vec<String>>,
    added_by: &'static str,
    state: &'static str,
    error: Option<String>,
    loaded: bool,
    reload_required: bool,
    /// The load report's warning while loaded (S-12.37): only S-11.4's note
    /// on a model's own limit below 32,768 tokens is built; `null`
    /// otherwise.
    memory_warning: Option<String>,
}

/// `GET /admin/model-info`'s answer: a local model's details (S-9.17), or
/// what Hugging Face says about a repo not on the computer (S-9.18).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the fields are the route's JSON fields (S-9.17)"
)]
#[schemars(rename = "ModelInfo")]
pub(crate) struct Details {
    model: String,
    name: Option<String>,
    vision: bool,
    embedding: bool,
    gguf: bool,
    quant: Option<String>,
    native_context: Option<u64>,
    size_bytes: Option<u64>,
    downloaded: bool,
    loaded: bool,
    load_settings: Option<LoadSettings>,
}

/// A header read, with the file's size and modification time then.
type Remembered = (u64, Option<SystemTime>, Option<Header>);

/// The library's state.
#[derive(Debug)]
pub(crate) struct Library {
    models_dir: PathBuf,
    /// The Hugging Face caches (S-2.17, S-19.40), only ever read, and the
    /// hidden models (S-19.5); set by the builders in [`disk`].
    sources: disk::Sources,
    /// The scan folders in effect, replaced at apply (S-19.15).
    scan: disk::scan_live::InEffect,
    /// The models found on disk, kept between updates (S-19.2).
    disk: disk::Disk,
    /// The `[[local_model]]` entries in effect, replaced at apply (S-2.9).
    local_models: RwLock<Arc<Vec<LocalModel>>>,
    /// The `[[alias]]` entries in effect, replaced at apply (S-9.12).
    aliases: RwLock<Arc<Vec<Alias>>>,
    models: Models,
    codes: Codes,
    headers: Mutex<HashMap<PathBuf, Remembered>>,
    /// The scan of the disk under way, if any.
    scans: Shared<(), Vec<Known>>,
    /// The header reads under way, by file.
    reads: Shared<PathBuf, Option<Header>>,
    /// The chat template reads under way, by file (S-9.19).
    templates: Shared<PathBuf, Option<String>>,
    /// The control-word source reads under way, by file (S-5.23).
    word_sources: Shared<PathBuf, Option<gguf::Source>>,
    /// The last list a scan gave.
    last: Mutex<Option<Vec<Known>>>,
    /// How long a request waits for the disk.
    wait: Duration,
    /// What opens the file manager (S-19.32): never started by test builds.
    opener: reveal::opener::Opener,
    /// The folder browser's home folder and drives (S-19.21).
    folders: browse::Folders,
    /// The cache sizes (S-19.36).
    caches: caches::Caches,
    /// The scan folders whose status walk runs now (S-19.18).
    walks: disk::scan_report::Walks,
}

/// The time left until `deadline`.
fn left(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now())
}

impl Library {
    /// The library of `local_models` and the downloads in `models_dir`,
    /// with the states in `models`; or why location codes cannot be made.
    pub(crate) fn new(
        models_dir: PathBuf,
        local_models: Vec<LocalModel>,
        models: Models,
    ) -> Result<Self, String> {
        Ok(Self {
            models_dir,
            sources: disk::Sources::default(),
            scan: disk::scan_live::InEffect::default(),
            disk: disk::Disk::default(),
            local_models: RwLock::new(Arc::new(local_models)),
            aliases: RwLock::new(Arc::new(Vec::new())),
            models,
            codes: Codes::new()?,
            headers: Mutex::new(HashMap::new()),
            scans: Shared::new(),
            reads: Shared::new(),
            templates: Shared::new(),
            word_sources: Shared::new(),
            last: Mutex::new(None),
            wait: WAIT,
            opener: reveal::opener::Opener::default(),
            folders: browse::Folders::default(),
            caches: caches::Caches::default(),
            walks: disk::scan_report::Walks::default(),
        })
    }

    /// The `[[local_model]]` entries in effect.
    pub(crate) fn local_models(&self) -> Arc<Vec<LocalModel>> {
        Arc::clone(
            &self
                .local_models
                .read()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// The entries an apply made take effect (S-2.9): a new entry can be
    /// loaded at once, a changed one loads with its new settings next time.
    ///
    /// The default embedding helper (S-15.37) stays in the list, unless an
    /// entry of the same name takes its place.
    pub(crate) fn set_local_models(&self, mut entries: Vec<LocalModel>) {
        let mut list = self
            .local_models
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let helper = list
            .iter()
            .find(|entry| self.models.helper_layers(&entry.name).is_some())
            .filter(|helper| !entries.iter().any(|entry| entry.name == helper.name))
            .cloned();
        entries.extend(helper);
        *list = Arc::new(entries);
    }

    /// Takes the helper's entry `name` off the list (S-15.37).
    pub(crate) fn remove_helper(&self, name: &str) {
        let mut list = self
            .local_models
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let entries: Vec<LocalModel> = list
            .iter()
            .filter(|entry| entry.name != name)
            .cloned()
            .collect();
        *list = Arc::new(entries);
    }

    /// Adds the helper's entry `helper` to the list, unless the list has
    /// an entry of its name (S-15.37).
    pub(crate) fn add_helper(&self, helper: LocalModel) {
        let mut list = self
            .local_models
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if list.iter().any(|entry| entry.name == helper.name) {
            return;
        }
        let mut entries = list.as_ref().clone();
        entries.push(helper);
        *list = Arc::new(entries);
    }

    /// Brings the models found on disk up to date with the disk (S-19.2),
    /// one update at a time, on the calling thread (a download that has
    /// just ended, start-up).
    pub(crate) fn update_now(&self) {
        let _ = self.updated();
    }

    /// [`Self::update_now`]: every local model, in the library's order,
    /// kept as the last list read.
    fn updated(&self) -> Vec<Known> {
        let scan = || {
            let entries = self.local_models();
            let mut all = known::scan(&self.models_dir, &self.sources(), &entries);
            let found = all.split_off(entries.len().min(all.len()));
            (all, found)
        };
        let publish = |list: &[Known]| {
            *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(list.to_vec());
        };
        self.disk.update(scan, &self.models, publish)
    }

    /// The names in the last list read, for unit tests.
    #[cfg(test)]
    pub(crate) fn last_names(&self) -> Vec<String> {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .flatten()
            .map(|known| known.name.clone())
            .collect()
    }

    /// The same library, waiting `wait` for the disk.
    #[cfg(test)]
    pub(crate) fn with_wait(mut self, wait: Duration) -> Self {
        self.wait = wait;
        self
    }

    /// Every local model, read from the disk by `deadline`; else the last
    /// list read, or the settings' models not looked for on disk; or why
    /// the scan failed.
    async fn current(self: &Arc<Self>, deadline: Instant) -> Result<Vec<Known>, String> {
        let library = Arc::clone(self);
        let scan = move || library.updated();
        match self.scans.run((), left(deadline), scan).await {
            Outcome::Done(list) => Ok(list),
            Outcome::Failed(reason) => Err(reason),
            Outcome::TimedOut => {
                tracing::warn!("the models folder did not answer in time; listing what is known");
                let last = self
                    .last
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                Ok(last.unwrap_or_else(|| {
                    known::settings_only(&self.models_dir, &self.local_models())
                }))
            }
        }
    }

    /// The library's rows (S-9.7); `paths` says whether the caller may see
    /// paths (the sign-in cookie may, the key may not, S-3.9); or why the
    /// disk could not be read.
    pub(crate) async fn rows(self: Arc<Self>, paths: bool) -> Result<Vec<Row>, String> {
        let deadline = Instant::now() + self.wait;
        let known = self.current(deadline).await?;
        Ok(known
            .into_iter()
            .map(|known| self.row(known, paths))
            .collect())
    }

    /// `known`'s row.
    fn row(&self, known: Known, paths: bool) -> Row {
        let (state, error) = self
            .models
            .state(&known.name)
            .unwrap_or((State::Unloaded, None));
        let shown = |path: &PathBuf| {
            if paths {
                path.to_string_lossy().into_owned()
            } else {
                String::new()
            }
        };
        Row {
            name: if !paths && is_location(&known.name) {
                self.codes.code(&known.name).unwrap_or_default()
            } else {
                known.name.clone()
            },
            title: known.title,
            author: known.author,
            quant: known.quant,
            repo: known.repo,
            downloaded: known.files.is_some(),
            size_bytes: if known.files.is_some() { known.size } else { 0 },
            location: known.location,
            removable: known.removable,
            files: known
                .files
                .as_ref()
                .map(|files| files.iter().map(shown).collect()),
            added_by: known.added_by,
            state: state.name(),
            error: if paths {
                error
            } else {
                error.as_deref().map(hide_paths)
            },
            loaded: state == State::Ready,
            reload_required: self.reload_required(&known.name, known.added_by),
            memory_warning: self.models.memory_warning(&known.name),
        }
    }

    /// Whether `name`'s model server is running and ready.
    fn is_loaded(&self, name: &str) -> bool {
        self.models.state(name).map(|(state, _)| state) == Some(State::Ready)
    }

    /// The header of `file`, remembered while its size and modification
    /// time stay the same.
    fn header(&self, file: &Path) -> Option<Header> {
        let meta = std::fs::metadata(file).ok()?;
        let stamp = (meta.len(), meta.modified().ok());
        {
            let headers = self.headers.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((len, modified, header)) = headers.get(file)
                && (*len, *modified) == stamp
            {
                return header.clone();
            }
        }
        let header = gguf::read(file);
        let mut headers = self.headers.lock().unwrap_or_else(PoisonError::into_inner);
        if headers.len() >= REMEMBERED {
            headers.clear();
        }
        headers.insert(file.to_path_buf(), (stamp.0, stamp.1, header.clone()));
        header
    }

    /// The details of the local model `given` names (S-9.17), `None` when
    /// it names none, or why the disk could not be read. The disk is
    /// waited for at most the library's wait in all.
    pub(crate) async fn details(self: Arc<Self>, given: String) -> Result<Option<Details>, String> {
        let deadline = Instant::now() + self.wait;
        let known = self.current(deadline).await?;
        let Ok(Some(known)) = self.named(known, &given, names::Forms::Aliases, false) else {
            return Ok(None);
        };
        let header = self.first_header(&known, deadline).await?;
        Ok(Some(self.describe(given, &known, header.as_ref())))
    }

    /// The header of `known`'s first file, read by `deadline` (else not
    /// known), or why the read failed.
    async fn first_header(
        self: &Arc<Self>,
        known: &Known,
        deadline: Instant,
    ) -> Result<Option<Header>, String> {
        let first = known
            .files
            .as_ref()
            .and_then(|files| files.first().cloned());
        let Some(file) = first else {
            return Ok(None);
        };
        let library = Arc::clone(self);
        let key = file.clone();
        let read = move || library.header(&file);
        match self.reads.run(key, left(deadline), read).await {
            Outcome::Done(header) => Ok(header),
            Outcome::Failed(reason) => Err(reason),
            Outcome::TimedOut => Ok(None),
        }
    }

    /// The details of `known`, asked for as `given`, with its header.
    fn describe(&self, given: String, known: &Known, header: Option<&Header>) -> Details {
        let file_name = known
            .files
            .as_ref()
            .and_then(|files| files.first())
            .map(|file| file_title(&file.to_string_lossy()));
        let repo = known
            .repo
            .as_deref()
            .map(|repo| repo.rsplit_once(':').map_or(repo, |(repo, _)| repo));
        let names: Vec<&str> = repo.into_iter().chain(file_name.as_deref()).collect();
        let native_context = facts::native_context(header);
        // What it would load with now: its entry, or the one a model found
        // on disk loads with, then what load route calls keep (S-10.6).
        let entries = self.local_models();
        let entry = entries
            .iter()
            .find(|model| model.name == known.name && known.added_by == "config")
            .cloned()
            .unwrap_or_else(|| {
                let file = known.files.as_ref().and_then(|files| files.first());
                target::downloaded_entry(&known.name, file.map(PathBuf::as_path), native_context)
            });
        let settings = self.models.in_effect(&known.name, entry);
        Details {
            model: given,
            name: Some(public_name(&known.name)),
            vision: known.vision,
            embedding: facts::embedding(header, &names),
            gguf: true,
            quant: known.source_quant.clone().or_else(|| {
                header
                    .and_then(|header| header.file_type)
                    .and_then(facts::file_type_name)
                    .map(str::to_owned)
            }),
            native_context,
            size_bytes: known.files.is_some().then_some(known.size),
            downloaded: known.files.is_some(),
            loaded: self.is_loaded(&known.name),
            load_settings: Some(LoadSettings::of(&settings)),
        }
    }
}

#[cfg(test)]
#[path = "library-tests.rs"]
mod tests;
