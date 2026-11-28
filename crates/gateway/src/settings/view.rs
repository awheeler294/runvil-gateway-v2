//! Reading the settings through the Gateway (feature 26, part 26b):
//! `GET /admin/env` (S-2.3) lists the variables the settings use by name
//! only, and `GET /admin/config` (S-2.6) answers the settings file as it
//! is on disk ([`config`]) with every setting's entry ([`entries`]): the
//! value in effect, where it comes from (S-2.2), when a change takes effect
//! and whether it can be changed through the Gateway (S-2.11). Secrets are
//! shown only as `"***"`, a `status` and a `hint` (S-2.12, [`secrets`]);
//! the routes are in `view/routes.rs`.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

pub(crate) mod config;
pub(crate) mod entries;
pub(crate) mod env;
pub(crate) mod hf_cache;
pub(crate) mod report;
pub(crate) mod routes;
pub(crate) mod secrets;

pub(crate) use report::Report;

use crate::settings::lock::Edits;
use crate::settings::revision::{self, Start};
use crate::settings::store::Store;
use crate::startup::places::Places;

/// The settings file as written at start-up, before its `${NAME}`
/// references were resolved. It may hold keys, so `Debug` never shows it.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Written(toml::Table);

impl Written {
    /// The file `table`, as written.
    pub(crate) fn new(table: toml::Table) -> Self {
        Self(table)
    }

    /// The table.
    pub(crate) fn table(&self) -> &toml::Table {
        &self.0
    }
}

impl fmt::Debug for Written {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Written(<the settings file as written>)")
    }
}

/// What the settings routes read: the settings file in use (C-12.1), and
/// what the settings in effect were at start-up.
#[derive(Debug)]
pub(crate) struct View {
    /// The settings file; `.env` is beside it (S-2.3).
    settings_file: PathBuf,
    /// The settings in effect (S-2.6), worked out at start-up and again at
    /// each apply (S-2.9).
    report: RwLock<Report>,
    /// What the report is worked out from besides the settings.
    rebuild: Option<report::Places>,
    /// What staging an edit needs (S-2.7); `None` only in tests of other
    /// routes.
    staging: Option<Staging>,
    /// Staging, reviewing, reverting and applying run one at a time
    /// (S-2.9).
    edits: Edits,
    /// Picked at start, so the revision moves at every start (E-1.1).
    start: Start,
}

/// What staging, reviewing, reverting and applying an edit read besides
/// the settings file (S-2.7 to S-2.10).
#[derive(Debug, Clone)]
pub(crate) struct Staging {
    /// The saved keys.
    pub(crate) store: Store,
    /// `gateway.state.toml`, the saved profile selection (C-12.2).
    pub(crate) state_file: PathBuf,
    /// The places as the environment gives them, before any settings (for
    /// S-2.20's overlaps).
    pub(crate) places: Places,
    /// The settings in effect, the file as written among them: what runs.
    pub(crate) live: Arc<crate::settings::live::Live>,
    /// The log's hidden values: keys applied join them (S-3.15).
    pub(crate) secrets: crate::log::Secrets,
    /// The change log (E-1.19).
    pub(crate) change_log: Arc<crate::settings::change_log::ChangeLog>,
}

impl View {
    /// The routes' view of `settings_file`, with no settings in effect
    /// known (for tests of other routes).
    pub(crate) fn new(settings_file: &Path) -> Self {
        Self {
            settings_file: settings_file.to_path_buf(),
            report: RwLock::new(Report::default()),
            rebuild: None,
            staging: None,
            edits: Edits::default(),
            start: Start::new(),
        }
    }

    /// This view, able to stage, review, revert and apply edits with
    /// `staging`.
    #[must_use]
    pub(crate) fn with_staging(mut self, staging: Staging) -> Self {
        self.staging = Some(staging);
        self
    }

    /// What staging needs, when set up.
    pub(crate) fn staging(&self) -> Option<&Staging> {
        self.staging.as_ref()
    }

    /// The lock of the settings edits.
    pub(crate) fn edits(&self) -> &Edits {
        &self.edits
    }

    /// This view, with `report` as the settings in effect, worked out
    /// with `places`.
    #[must_use]
    pub(crate) fn with_report(mut self, report: Report, places: report::Places) -> Self {
        self.report = RwLock::new(report);
        self.rebuild = Some(places);
        self
    }

    /// Works the report out again for the settings in effect `settings`
    /// after an apply (S-2.9), with the scan folders now in use
    /// `scan_dirs` (S-19.15): what waits for the next start keeps its
    /// entry as it was.
    pub(crate) fn applied(
        &self,
        settings: &crate::settings::Settings,
        scan_dirs: &[crate::library::disk::scan::ScanDir],
    ) {
        let Some(places) = &self.rebuild else {
            return;
        };
        let places = report::Places {
            scan_dirs: scan_dirs.to_vec(),
            ..places.clone()
        };
        let var = |name: &str| std::env::var(name).ok();
        let fresh =
            Report::at_start(&places.start(settings, (&var, &|name| std::env::var_os(name))));
        let mut report = self.report.write().unwrap_or_else(PoisonError::into_inner);
        *report = fresh.kept_from(&report);
    }

    /// The configuration's revision now (E-1.1); it reads the files, so
    /// it is called from blocking work.
    pub(crate) fn revision(&self) -> String {
        let store = self.staging.as_ref().map(|staging| &staging.store);
        revision::of(&self.start, &revision::files(&self.settings_file, store))
    }

    /// Logs a hand edit of the settings file when it differs from the
    /// change log's newest entry (E-1.19). Called at start and, holding the
    /// edit lock, by the configuration routes, so an apply's own write is
    /// never taken for one.
    pub(crate) fn notice_hand_edits(&self) {
        if let Some(staging) = &self.staging {
            staging
                .change_log
                .notice(&self.settings_file, &|| self.revision());
        }
    }

    /// Logs `action` by `by` with the rows `changes`, at the revision now
    /// (E-1.19); called holding the edit lock.
    pub(crate) fn log_change(
        &self,
        action: crate::settings::change_log::Action,
        by: &crate::settings::stage::review::by::By,
        changes: &[crate::settings::stage::review::rows::Change],
    ) {
        if let Some(staging) = &self.staging {
            let entry = crate::settings::change_log::Entry {
                action,
                by: crate::settings::change_log::Author::of(by),
                revision: self.revision(),
                changes,
                key: None,
            };
            staging.change_log.add(&self.settings_file, &entry);
        }
    }

    /// Logs a named key made or revoked (`action`) by `by`, at the
    /// revision now (E-1.19).
    pub(crate) fn log_key(
        &self,
        action: crate::settings::change_log::Action,
        by: &crate::settings::stage::review::by::By,
        key: crate::settings::change_log::KeyFacts,
    ) {
        if let Some(staging) = &self.staging {
            let entry = crate::settings::change_log::Entry {
                action,
                by: crate::settings::change_log::Author::of(by),
                revision: self.revision(),
                changes: &[],
                key: Some(key),
            };
            staging.change_log.add_key(&entry);
        }
    }

    /// The settings file.
    pub(crate) fn settings_file(&self) -> &Path {
        &self.settings_file
    }

    /// The settings in effect.
    pub(crate) fn report(&self) -> Report {
        self.report
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
