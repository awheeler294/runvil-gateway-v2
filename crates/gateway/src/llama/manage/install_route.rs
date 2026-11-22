//! Installing from the Settings page (S-13.42): `POST /admin/llama/install`.
//!
//! The body is checked first (other keys, values of the wrong kind, an
//! unknown backend: 400), then, in order: a program named by the setting
//! or `RUNVIL_LLAMA_SERVER` (409 `llama_update_unsupported`), the
//! Gateway's own install already in use (409 `llama_already_installed`),
//! a llama.cpp job running (409 `llama_update_running`), and the install
//! folder holding files but no install record without `replace` (409
//! `llama_folder_not_empty`). Then the job is taken (operation `install`)
//! and the install runs in the background with the backend asked for
//! (`auto` when left out) and `confirm_large` (S-13.10, named so in its
//! refusal, OVERNIGHT-DECISIONS.md 183), its lookups starting the
//! rate-limit hold without checking it (S-13.9). Nothing is unloaded. On
//! success the program is looked for again (S-13.1); either way the kept
//! latest release is dropped (S-13.23).

use std::path::PathBuf;

use axum::http::StatusCode;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Manage;
use super::job::{JobState, Operation, Start, View};
use crate::http::error::{ApiError, ErrorType};
use crate::llama::choose::{self, AUTO};
use crate::llama::find::Source;
use crate::llama::install::{self, Request};
use crate::llama::record;
use crate::llama::size;
use crate::progress::Progress;

/// The job's message when the install fails (S-13.42).
pub(crate) const FAILED: &str = "The install failed; the llama.cpp folder was left as it was.";

/// The refusal while the Gateway's own install is in use.
pub(crate) const ALREADY_INSTALLED: &str =
    "llama.cpp is already installed; update it or switch its build instead";

/// The refusal while a llama.cpp job runs.
pub(crate) const RUNNING: &str = "llama.cpp is already being installed or updated";

/// The refusal while start-up is still looking for the program past the
/// overall limit (OVERNIGHT-DECISIONS.md 191).
pub(crate) const STILL_LOOKING: &str =
    "the Gateway is still looking for llama.cpp after starting; try again shortly";

/// The confirmation the route's large-download refusal names (S-13.10).
pub(crate) const CONFIRM_LARGE: &str = "confirm_large";

/// The body's keys.
const KEYS: [&str; 3] = ["backend", "confirm_large", "replace"];

/// `POST /admin/llama/install`'s body (S-13.42), for the OpenAPI document
/// only: [`parse`] reads the body itself, so its refusals keep the spec's
/// words. The body may be empty.
#[derive(Deserialize, JsonSchema)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
#[schemars(rename = "LlamaInstallRequest")]
#[serde(deny_unknown_fields)]
pub(crate) struct InstallRequest {
    /// `auto` (when left out), `cpu`, `cuda`, `rocm`, `vulkan` or `metal`.
    pub(crate) backend: Option<String>,
    /// Download a build over 1 GB.
    pub(crate) confirm_large: Option<bool>,
    /// Replace the files in the llama.cpp folder when it holds files but no
    /// install of the Gateway's own.
    pub(crate) replace: Option<bool>,
}

/// `POST /admin/llama/install`'s answer (S-13.42).
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[schemars(rename = "LlamaInstallStarted")]
pub(crate) struct Started {
    /// Always true.
    pub(crate) started: bool,
    /// The llama.cpp job, now running.
    pub(crate) job: View,
}

/// What the body asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asked {
    /// The backend, or `auto`.
    pub(crate) backend: String,
    /// Whether a download over 1 GB is confirmed.
    pub(crate) confirm_large: bool,
    /// Whether files that are not an install may be replaced.
    pub(crate) replace: bool,
}

/// The body (S-13.42): empty, or a JSON object with only [`KEYS`].
pub(crate) fn parse(bytes: &[u8]) -> Result<Asked, ApiError> {
    let mut asked = Asked {
        backend: AUTO.to_owned(),
        confirm_large: false,
        replace: false,
    };
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(asked);
    }
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|error| ApiError::malformed(format!("Invalid JSON in request body: {error}")))?;
    let Value::Object(object) = value else {
        return Err(ApiError::malformed("the body must be a JSON object"));
    };
    if let Some(other) = object.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(ApiError::malformed(format!(
            "unknown field `{other}`; expected backend, confirm_large or replace"
        )));
    }
    let flag = |name: &str| match object.get(name) {
        None => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(ApiError::malformed(format!(
            "`{name}` must be true or false"
        ))),
    };
    asked.confirm_large = flag("confirm_large")?;
    asked.replace = flag("replace")?;
    match object.get("backend") {
        None => {}
        Some(Value::String(backend)) => backend.clone_into(&mut asked.backend),
        Some(_) => return Err(ApiError::malformed("`backend` must be a string")),
    }
    choose::check_name(&asked.backend).map_err(ApiError::malformed)?;
    Ok(asked)
}

/// A 409 with `code` and `message`.
fn conflict(code: &'static str, message: impl Into<String>) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorType::InvalidRequest,
        code,
        message,
    )
}

impl Manage {
    /// S-13.42's refusals after the body's, in order, once start-up has
    /// looked for the program (waited for within the overall limit,
    /// OVERNIGHT-DECISIONS.md 191); then the job is taken. The job, running.
    pub(crate) async fn start_install(&self, asked: &Asked) -> Result<View, ApiError> {
        if !self.wait_for_look().await {
            return Err(conflict("llama_update_running", STILL_LOOKING));
        }
        let source = self.source();
        match source {
            Some(Source::ConfigFile | Source::Env) => {
                let reason = super::unsupported_reason(source).unwrap_or_default();
                return Err(conflict("llama_update_unsupported", reason));
            }
            Some(Source::Own) => {
                return Err(conflict("llama_already_installed", ALREADY_INSTALLED));
            }
            Some(Source::Path) | None => {}
        }
        let running = || conflict("llama_update_running", RUNNING);
        if self.job.view().state == JobState::Running {
            return Err(running());
        }
        let folder = &self.folders.install;
        let installed = record::read(folder);
        if !asked.replace && installed.is_none() && !crate::llama::is_empty(folder) {
            return Err(conflict(
                "llama_folder_not_empty",
                format!(
                    "{} holds files that are not the Gateway's own llama.cpp install; install again with replace to replace them",
                    folder.display()
                ),
            ));
        }
        let start = Start {
            operation: Operation::Install,
            requested_backend: Some(&asked.backend),
            from_tag: installed.as_ref().map(|record| record.tag.as_str()),
            automatic: false,
        };
        if !self.job.begin(start) {
            return Err(running());
        }
        Ok(self.job.view())
    }

    /// Runs the install [`Manage::start_install`] started, showing its
    /// progress in `progress`; on a thread that may block. On success the
    /// program is looked for again (S-13.1) and handed to `found` before
    /// the job ends; `loaded` says whether a local model is loaded now, and
    /// the job needs loading again when one was when the install started
    /// or is when it ends (OVERNIGHT-DECISIONS.md 194). Either way the kept
    /// latest release is dropped (S-13.23).
    pub(crate) fn run_install(
        &self,
        asked: &Asked,
        progress: &Progress,
        loaded: impl Fn() -> bool,
        found: impl FnOnce(Result<PathBuf, String>),
    ) {
        let loaded_at_start = loaded();
        let request = Request {
            tag: None,
            backend: Some(&asked.backend),
            large_allowed: asked.confirm_large,
            confirm_with: CONFIRM_LARGE,
            job: Some(&self.job),
            hold: Some(&self.hold),
        };
        let installed = install::blocking(&self.folders, &self.environment, progress, request);
        // Only its own text, never a model load's (OVERNIGHT-DECISIONS.md
        // 195).
        progress.clear_if(|summary| install::is_install_text(&summary.text));
        self.latest.forget();
        match (installed, record::read(&self.folders.install)) {
            (Ok(_), Some(record)) => {
                let setting = self.setting.as_deref();
                let look = crate::llama::look(&self.folders, setting, &self.environment);
                self.found(crate::llama::source_of(&look, setting));
                found(crate::llama::program(look));
                self.job.succeed(
                    &record.tag,
                    loaded_at_start || loaded(),
                    format!("Installed llama.cpp {} ({}).", record.tag, record.backend),
                );
            }
            (Ok(_), None) => self.job.fail(FAILED, "the new install has no record"),
            (Err(reason), _) if size::is_too_large(&reason, CONFIRM_LARGE) => {
                self.job.fail(&reason, &reason);
            }
            (Err(reason), _) => self.job.fail(FAILED, &reason),
        }
    }
}

#[cfg(test)]
#[path = "install_route-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "install_route-wait-tests.rs"]
mod wait_tests;

#[cfg(test)]
#[path = "install_route-run-tests.rs"]
mod run_tests;
