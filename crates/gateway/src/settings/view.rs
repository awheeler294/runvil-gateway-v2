//! Reading the settings through the Gateway (feature 26, part 26b):
//! `GET /admin/env` (S-2.3, in `view/routes.rs`), which lists the
//! variables the settings use by name only, and how a secret is shown in
//! place of its value (S-2.12).

use std::path::{Path, PathBuf};

pub(crate) mod env;
mod routes;
pub(crate) mod secrets;

/// What the settings routes read: the settings file in use (C-12.1).
#[derive(Debug)]
pub(crate) struct View {
    /// The settings file; `.env` is beside it (S-2.3).
    settings_file: PathBuf,
}

impl View {
    /// The routes' view of `settings_file`.
    pub(crate) fn new(settings_file: &Path) -> Self {
        Self {
            settings_file: settings_file.to_path_buf(),
        }
    }

    /// The settings file.
    pub(crate) fn settings_file(&self) -> &Path {
        &self.settings_file
    }
}
