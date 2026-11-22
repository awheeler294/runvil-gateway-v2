//! The switch in the background (S-13.33).
//!
//! First, with no model stopped: the installed release is read by its tag
//! (S-13.4), its build for the backend asked for is picked (S-13.7) and must
//! be that backend (for `auto`, the automatic choice), and the large-download
//! rule applies unless it is the build already installed (S-13.10). A
//! failure ends the job saying no model was stopped, with loads still
//! allowed. Only then are new loads refused (S-13.27) and every local model
//! unloaded with force. For the build already installed only the record is
//! rewritten (a new file renamed over it); otherwise the install runs
//! (S-13.11 to S-13.15), its lookups starting the rate-limit hold (S-13.9).
//! On success the program is looked for again (S-13.1). Either way, once
//! models were stopped, the kept latest release is dropped (S-13.23) and,
//! with the job's end, loads are allowed again.

use std::path::PathBuf;

use super::Manage;
use super::install_route::CONFIRM_LARGE;
use super::switch::Asked;
use crate::llama::choose::{AUTO, Platform};
use crate::llama::install::{self, Request};
use crate::llama::loads::Loads;
use crate::llama::record::{self, Record};
use crate::llama::remember;
use crate::llama::size;
use crate::progress::Progress;
use crate::system::hardware::{self, Hardware};

/// The job's message when a check fails before any model is stopped.
pub(crate) fn not_stopped(backend: &str) -> String {
    format!("Could not switch llama.cpp to {backend}; no model was stopped.")
}

/// The job's message when the switch fails after models were stopped.
pub(crate) fn failed(backend: &str) -> String {
    format!("Could not switch llama.cpp to {backend}.")
}

/// The job's message when the switch to `backend` succeeded; `reload`
/// when a model had been loaded.
pub(crate) fn now_running(backend: &str, reload: bool) -> String {
    let reload = if reload {
        " Reload your model to use it."
    } else {
        ""
    };
    format!("llama.cpp is now running on {backend}.{reload}")
}

/// `record` with the choice `backend` remembered and available (S-13.33).
pub(crate) fn rechosen(record: &Record, backend: &str) -> Record {
    Record {
        backend_choice: Some(backend.to_owned()),
        backend_choice_unavailable: false,
        ..record.clone()
    }
}

/// What the checks before stopping models found.
#[derive(Debug)]
struct Checked {
    /// The install record now.
    record: Record,
    /// Whether the build picked is the one installed.
    same: bool,
}

impl Manage {
    /// Runs the switch [`Manage::start_switch`] started, unloading the
    /// local models of `loads` and showing the install's progress in
    /// `progress`; on a thread that may block. On success the program is
    /// looked for again (S-13.1) and handed to `found` before the job ends.
    pub(crate) fn run_switch(
        &self,
        asked: &Asked,
        loads: &Loads,
        progress: &Progress,
        found: impl FnOnce(Result<PathBuf, String>),
    ) {
        let backend = asked.backend.as_str();
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                let reason = format!("cannot start the switch's async runtime ({error})");
                self.job
                    .fail_before_stopping(&not_stopped(backend), &reason);
                return;
            }
        };
        let hardware = hardware::once(&self.environment.tools);
        let checked = match runtime.block_on(self.switch_checked(asked, &hardware)) {
            Ok(checked) => checked,
            Err(reason) => {
                self.job
                    .fail_before_stopping(&not_stopped(backend), &reason);
                return;
            }
        };
        self.job.refuse_loads();
        // Forced, so no model refuses; a failure cannot happen, and counts
        // as a model stopped.
        let stopped = runtime.block_on(loads.unload_all(true)).unwrap_or(true);
        drop(runtime);
        let switched = if checked.same {
            let rewritten = rechosen(&checked.record, backend);
            record::write(&self.folders.install, &rewritten).map_err(|error| {
                format!(
                    "cannot write the install record in {} ({error})",
                    self.folders.install.display()
                )
            })
        } else {
            let request = Request {
                tag: Some(&checked.record.tag),
                backend: Some(backend),
                large_allowed: asked.confirm_large,
                confirm_with: CONFIRM_LARGE,
                job: Some(&self.job),
                hold: Some(&self.hold),
            };
            let installed = install::blocking(&self.folders, &self.environment, progress, request);
            progress.clear_if(|summary| install::is_install_text(&summary.text));
            installed.map(|_| ())
        };
        self.latest.forget();
        match (switched, record::read(&self.folders.install)) {
            (Ok(()), Some(record)) => {
                self.look_again(found);
                let message = now_running(&record.backend, stopped);
                self.job.succeed(&record.tag, stopped, message);
            }
            (Ok(()), None) => self
                .job
                .fail(&failed(backend), "the new install has no record"),
            (Err(reason), _) => self.job.fail(&failed(backend), &reason),
        }
    }

    /// The checks before any model is stopped (S-13.33).
    async fn switch_checked(&self, asked: &Asked, hardware: &Hardware) -> Result<Checked, String> {
        let backend = asked.backend.as_str();
        let platform = Platform::this();
        let installed = record::read(&self.folders.install)
            .ok_or("the Gateway's llama.cpp install has no record")?;
        let lookups = Request {
            hold: Some(&self.hold),
            ..Request::default()
        };
        let github = install::github(&self.environment, &lookups)?;
        let release = github.chosen_release(Some(&installed.tag)).await?;
        let decided = remember::decide(Some(backend), Some(&installed), hardware, platform)?;
        let (picked, unavailable) = remember::pick(&release, &decided, hardware, platform)?;
        if unavailable
            || decided.backend_choice != backend
            || (backend != AUTO && picked.backend != backend)
        {
            return Err(format!(
                "No {backend} llama.cpp build is available for this machine."
            ));
        }
        let same = picked.build.name == installed.asset && release.tag_name == installed.tag;
        if !same {
            size::check(&picked, asked.confirm_large, CONFIRM_LARGE)?;
        }
        Ok(Checked {
            record: installed,
            same,
        })
    }
}

#[cfg(test)]
#[path = "switch_run-tests.rs"]
mod tests;
