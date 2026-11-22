//! The builds this computer can use (S-13.31): `GET /admin/llama/backend`'s
//! answer.
//!
//! One option per backend, in the order `cpu`, `cuda`, `rocm`, `vulkan`,
//! `metal`, each checked as a backend asked for (S-13.6) and then picked
//! from the latest release (S-13.7); none when that release cannot be
//! read, or when the settings or the environment name the program. The
//! latest release is the one kept for a day (S-13.23), looked up for the
//! Gateway's own install, a program found on `PATH` or none
//! (OVERNIGHT-DECISIONS.md 192), never during a rate-limit hold (S-13.9).
//! The hardware look (the one kept for this run, OVERNIGHT-DECISIONS.md
//! 188) and the lookup share the update check's overall limit
//! (OVERNIGHT-DECISIONS.md 186, 193).

use schemars::JsonSchema;
use serde::Serialize;

use super::job::View;
use super::{Manage, source_name, unsupported_reason};
use crate::llama::choose::{self, AUTO, Platform};
use crate::llama::find::Source;
use crate::llama::github::Release;
use crate::llama::pick::pick;
use crate::llama::record::{self, BACKENDS, Record};
use crate::llama::size;
use crate::system::hardware::{self, Hardware};

/// `GET /admin/llama/backend`'s answer (S-13.31).
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[schemars(rename = "LlamaBuilds")]
pub(crate) struct Builds {
    /// Whether the Gateway manages the program in use: only its own
    /// install.
    pub(crate) supported: bool,
    /// Why not, when not supported; else null.
    pub(crate) reason: Option<&'static str>,
    /// Where the program in use came from: `config_file`, `env`, `own`,
    /// `path` or `none`.
    pub(crate) source: &'static str,
    /// The installed build's backend.
    pub(crate) backend: Option<String>,
    /// The automatic choice on this computer: `cpu`, `cuda`, `rocm`,
    /// `vulkan` or `metal`.
    pub(crate) automatic: &'static str,
    /// The installed release.
    pub(crate) installed_tag: Option<String>,
    /// The remembered choice: a backend, or `auto` (also without an
    /// install).
    pub(crate) backend_choice: String,
    /// Whether the installed build is the one the remembered choice asks
    /// for.
    pub(crate) backend_choice_applied: bool,
    /// One option per backend: `cpu`, `cuda`, `rocm`, `vulkan`, `metal`;
    /// empty when the latest release cannot be read, or when the settings
    /// or the environment name the program.
    pub(crate) options: Vec<BuildOption>,
    /// Why the latest release could not be looked up.
    pub(crate) error: Option<String>,
    /// The llama.cpp job (S-13.26).
    pub(crate) job: View,
}

/// One backend and the latest release's build of it for this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "LlamaBuildOption")]
pub(crate) struct BuildOption {
    /// `cpu`, `cuda`, `rocm`, `vulkan` or `metal`.
    pub(crate) backend: &'static str,
    /// Whether the latest release has a build of it for this computer.
    pub(crate) available: bool,
    /// Why not, when not available; else null.
    pub(crate) unavailable_reason: Option<String>,
    /// The latest release.
    pub(crate) release_tag: String,
    /// The build file, when available.
    pub(crate) asset: Option<String>,
    /// Its download size, NVIDIA's libraries included, when available.
    pub(crate) download_size_bytes: Option<u64>,
}

/// One option per backend for `release` on this computer (S-13.31, S-13.7).
pub(crate) fn options(
    release: &Release,
    hardware: &Hardware,
    platform: Platform,
) -> Vec<BuildOption> {
    BACKENDS
        .into_iter()
        .map(|backend| {
            let picked = choose::choose(Some(backend), None, hardware, platform)
                .and_then(|choice| pick(release, choice, hardware, platform));
            let (available, unavailable_reason, asset, download_size_bytes) = match picked {
                Ok(picked) => (
                    true,
                    None,
                    Some(picked.build.name.clone()),
                    Some(size::download_bytes(&picked)),
                ),
                Err(reason) => (false, Some(reason), None, None),
            };
            BuildOption {
                backend,
                available,
                unavailable_reason,
                release_tag: release.tag_name.clone(),
                asset,
                download_size_bytes,
            }
        })
        .collect()
}

/// The choice `record` remembers (S-13.19): its `backend_choice`, else,
/// in an old record, the backend it records (S-13.20); `auto` without a
/// record.
pub(crate) fn remembered(record: Option<&Record>) -> String {
    record.map_or_else(
        || AUTO.to_owned(),
        |record| {
            record
                .backend_choice
                .clone()
                .unwrap_or_else(|| record.backend.clone())
        },
    )
}

/// `backend_choice_applied` (S-13.31): true without a record; for a
/// backend, when it is the installed one; for `auto`, when the automatic
/// choice against the latest release (`automatic_build`, `None` when that
/// release cannot be read) is the installed one.
pub(crate) fn applied(record: Option<&Record>, automatic_build: Option<&str>) -> bool {
    let Some(installed) = record else {
        return true;
    };
    let choice = remembered(record);
    if choice == AUTO {
        automatic_build == Some(installed.backend.as_str())
    } else {
        choice == installed.backend
    }
}

impl Manage {
    /// The build list (S-13.31).
    pub(crate) async fn builds(&self) -> Builds {
        let source = self.source();
        let reason = unsupported_reason(source);
        let installed = if reason.is_none() {
            record::read(&self.folders.install)
        } else {
            None
        };
        // Options for an install of the Gateway's own, now or to come
        // (OVERNIGHT-DECISIONS.md 192).
        let listed = matches!(source, Some(Source::Own | Source::Path) | None);
        let tools = self.environment.tools.clone();
        let mut looked_at = None;
        let looked = tokio::time::timeout(self.update_limit, async {
            let hardware = tokio::task::spawn_blocking(move || hardware::once(&tools))
                .await
                .unwrap_or_default();
            looked_at = Some(hardware.clone());
            let latest = if listed {
                let asked = self.latest.get(false, &self.hold, || self.ask_latest());
                Some(asked.await)
            } else {
                None
            };
            (hardware, latest)
        })
        .await;
        // Past the overall limit: as when GitHub cannot be reached, kept as
        // a failure only when the lookup was what ran late
        // (OVERNIGHT-DECISIONS.md 186, 193).
        let (hardware, latest) = looked.unwrap_or_else(|_| match looked_at {
            Some(hardware) => (hardware, Some(self.latest.keep(Err(self.too_late())))),
            None => (Hardware::default(), Some(Err(self.too_late()))),
        });
        let platform = Platform::this();
        let automatic = choose::automatic(&hardware, platform);
        let mut builds = Builds {
            supported: reason.is_none(),
            reason,
            source: source_name(source),
            backend: installed.as_ref().map(|record| record.backend.clone()),
            automatic: automatic.backend,
            installed_tag: installed.as_ref().map(|record| record.tag.clone()),
            backend_choice: remembered(installed.as_ref()),
            backend_choice_applied: applied(installed.as_ref(), None),
            options: Vec::new(),
            error: None,
            job: self.job.view(),
        };
        match latest {
            None => {}
            Some(Ok(release)) => {
                let automatic_build = pick(&release, automatic, &hardware, platform)
                    .ok()
                    .map(|picked| picked.backend);
                builds.backend_choice_applied = applied(installed.as_ref(), automatic_build);
                builds.options = options(&release, &hardware, platform);
            }
            Some(Err(error)) => builds.error = Some(error),
        }
        builds.job = self.job.view();
        builds
    }
}

#[cfg(test)]
#[path = "builds-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "builds-manage-tests.rs"]
mod manage_tests;
