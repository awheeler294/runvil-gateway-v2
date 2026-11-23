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

pub(crate) mod config;
pub(crate) mod entries;
pub(crate) mod env;
pub(crate) mod hf_cache;
pub(crate) mod report;
mod routes;
pub(crate) mod secrets;

pub(crate) use report::Report;

use crate::settings::lock::Edits;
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
    /// The settings in effect, worked out at start-up (S-2.6).
    report: Report,
    /// What staging an edit needs (S-2.7); `None` only in tests of other
    /// routes.
    staging: Option<Staging>,
    /// Staging, reviewing, reverting and applying run one at a time
    /// (S-2.9).
    edits: Edits,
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
    /// The settings file as written at start-up: what runs.
    pub(crate) written: Written,
    /// The log's hidden values: keys applied join them (S-3.15).
    pub(crate) secrets: crate::log::Secrets,
}

impl View {
    /// The routes' view of `settings_file`, with no settings in effect
    /// known (for tests of other routes).
    pub(crate) fn new(settings_file: &Path) -> Self {
        Self {
            settings_file: settings_file.to_path_buf(),
            report: Report::default(),
            staging: None,
            edits: Edits::default(),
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

    /// This view, with `report` as the settings in effect.
    #[must_use]
    pub(crate) fn with_report(mut self, report: Report) -> Self {
        self.report = report;
        self
    }

    /// The settings file.
    pub(crate) fn settings_file(&self) -> &Path {
        &self.settings_file
    }

    /// The settings in effect.
    pub(crate) fn report(&self) -> &Report {
        &self.report
    }
}
