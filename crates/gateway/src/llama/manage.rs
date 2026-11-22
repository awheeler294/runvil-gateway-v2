//! The program's own llama.cpp while the Gateway runs (section 13): where
//! the program in use came from (S-13.22), the llama.cpp job ([`job`],
//! S-13.26), the latest release kept for a day ([`cache`], S-13.23),
//! GitHub's rate-limit hold ([`hold`], S-13.9), the update check
//! ([`update_check`], `GET /admin/llama/update`, S-13.24), the build list
//! ([`builds`], `GET /admin/llama/backend`, S-13.31), the install route
//! ([`install_route`], `POST /admin/llama/install`, S-13.42), the update
//! ([`update`], `POST /admin/llama/update`, S-13.25) and the switch
//! ([`switch`], `POST /admin/llama/backend`, S-13.32, S-13.33) and the
//! release notes ([`notes`], `GET /admin/llama/release-notes`, S-13.28 to
//! S-13.30); their routes are in `routes`. Named `manage`, since `llama::job` is the
//! Windows job object.

mod body;
pub(crate) mod builds;
pub(crate) mod cache;
pub(crate) mod hold;
pub(crate) mod install_route;
pub(crate) mod job;
pub(crate) mod notes;
mod routes;
pub(crate) mod switch;
mod switch_run;
pub(crate) mod update;
pub(crate) mod update_check;

use std::path::PathBuf;
use std::sync::{Arc, PoisonError};

use axum::http::StatusCode;
use std::time::{Duration, SystemTime};

use super::Environment;
use super::choose::{Choice, Platform};
use super::fallback::SharedSource;
use super::find::Source;
use super::github::{GitHub, REPO, Release};
use super::pick::pick;
use super::place::Folders;
use super::record::{self, BACKENDS, Record};
use super::size;
use crate::http::error::{ApiError, ErrorType};
use crate::system::hardware;
use update_check::Check;

/// A 409 with `code` and `message` (S-13.25, S-13.42).
pub(crate) fn conflict(code: &'static str, message: impl Into<String>) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorType::InvalidRequest,
        code,
        message,
    )
}

/// The reason the Gateway cannot update the program from `source`
/// (S-13.22); `None` for its own install.
pub(crate) fn unsupported_reason(source: Option<Source>) -> Option<&'static str> {
    match source {
        Some(Source::Own) => None,
        Some(Source::ConfigFile) => Some(
            "llama_server_path in gateway.toml names the llama-server to use; the Gateway only updates its own install",
        ),
        Some(Source::Env) => Some(
            "RUNVIL_LLAMA_SERVER names the llama-server to use; the Gateway only updates its own install",
        ),
        Some(Source::Path) | None => Some(
            "the Gateway has no llama.cpp install of its own; install one from the Settings page or with runvil-gateway --install-llama-cpp",
        ),
    }
}

/// The source's name (S-13.22): `none` when nothing was found.
pub(crate) fn source_name(source: Option<Source>) -> &'static str {
    source.map_or("none", Source::name)
}

/// The update check's overall limit (OVERNIGHT-DECISIONS.md 186).
pub(crate) const UPDATE_LIMIT: Duration = Duration::from_secs(30);

/// The program's own llama.cpp, while the Gateway runs; one per Gateway.
#[derive(Debug)]
pub(crate) struct Manage {
    /// The llama.cpp job.
    pub(crate) job: job::Job,
    /// Where the program in use came from; `None` until found, or when
    /// nothing was. Shared with the processor fallback (S-13.35).
    source: SharedSource,
    /// The install folder and its working folders.
    folders: Folders,
    /// GitHub's address and token, and the graphics tools.
    environment: Environment,
    /// The latest release, kept (S-13.23).
    latest: cache::Latest,
    /// GitHub's rate-limit hold (S-13.9), shared with the automatic
    /// install's lookups.
    pub(crate) hold: hold::Hold,
    /// The update check's overall limit: [`UPDATE_LIMIT`], shorter in tests.
    update_limit: Duration,
    /// The release notes' reads, kept (S-13.28).
    notes: notes::kept::Kept,
    /// `[local] llama_server_path`, for looking for the program again
    /// after an install (S-13.1).
    setting: Option<PathBuf>,
    /// Whether start-up has repaired, stopped leftovers and looked for the
    /// program, and taken the job for any automatic install: until then
    /// `source` is "not looked yet", not "none" (OVERNIGHT-DECISIONS.md
    /// 191).
    looked: tokio::sync::watch::Sender<bool>,
}

impl Manage {
    /// The program's own llama.cpp in `folders`, asking GitHub as
    /// `environment` says.
    pub(crate) fn new(folders: Folders, environment: Environment) -> Self {
        Self {
            job: job::Job::default(),
            source: SharedSource::default(),
            folders,
            environment,
            latest: cache::Latest::default(),
            hold: hold::Hold::default(),
            update_limit: UPDATE_LIMIT,
            notes: notes::kept::Kept::default(),
            setting: None,
            looked: tokio::sync::watch::channel(false).0,
        }
    }

    /// The same, with `[local] llama_server_path` set to `setting`.
    pub(crate) fn with_setting(mut self, setting: Option<PathBuf>) -> Self {
        self.setting = setting;
        self
    }

    /// For unit tests: no install, GitHub out of reach, start-up's look
    /// ended.
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        let none = std::path::PathBuf::new;
        let manage = Self::new(
            Folders {
                install: none(),
                download: none(),
                staging: none(),
                rollback: none(),
            },
            Environment {
                github_api: Some("http://127.0.0.1:9".to_owned()),
                ..Environment::default()
            },
        );
        manage.look_ended();
        manage
    }

    /// For unit tests: start-up has not looked for the program yet.
    #[cfg(test)]
    pub(crate) fn look_pending(&self) {
        self.looked.send_replace(false);
    }

    /// The same with the update check's overall limit `limit`, for tests.
    #[cfg(test)]
    pub(crate) fn with_update_limit(mut self, limit: Duration) -> Self {
        self.update_limit = limit;
        self
    }

    /// The look for the program (S-13.1) found it at `source`, or nothing.
    pub(crate) fn found(&self, source: Option<Source>) {
        *self.source.lock().unwrap_or_else(PoisonError::into_inner) = source;
    }

    /// Start-up has looked for the program and, when it installs llama.cpp
    /// automatically, taken the job (OVERNIGHT-DECISIONS.md 191).
    pub(crate) fn look_ended(&self) {
        self.looked.send_replace(true);
    }

    /// Waits, within the overall limit, for start-up's look to end
    /// (OVERNIGHT-DECISIONS.md 191); whether it has.
    pub(crate) async fn wait_for_look(&self) -> bool {
        let mut looked = self.looked.subscribe();
        matches!(
            tokio::time::timeout(self.update_limit, looked.wait_for(|looked| *looked)).await,
            Ok(Ok(_))
        )
    }

    /// Looks for the program again after an install, update or switch
    /// (S-13.1), noting where it came from and handing it to `found`.
    pub(crate) fn look_again(&self, found: impl FnOnce(Result<PathBuf, String>)) {
        let setting = self.setting.as_deref();
        let look = super::look(&self.folders, setting, &self.environment);
        self.found(super::source_of(&look, setting));
        found(super::program(look));
    }

    /// Where the program in use came from, as the processor fallback reads
    /// it (S-13.35).
    pub(crate) fn shared_source(&self) -> SharedSource {
        Arc::clone(&self.source)
    }

    /// Where the program in use came from.
    pub(crate) fn source(&self) -> Option<Source> {
        *self.source.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The update check (S-13.24); `force` asks GitHub again (S-13.23).
    /// The lookup and the size stop after the overall limit
    /// (OVERNIGHT-DECISIONS.md 186).
    pub(crate) async fn update_check(&self, force: bool) -> Check {
        let source = self.source();
        let reason = unsupported_reason(source);
        let mut update = Check {
            supported: reason.is_none(),
            reason,
            source: source_name(source),
            release_repo: REPO,
            installed_tag: None,
            installed_at: None,
            backend: None,
            latest_tag: None,
            update_available: false,
            stale: false,
            age_days: None,
            update_size_bytes: None,
            error: None,
            job: self.job.view(),
        };
        if reason.is_some() {
            return update;
        }
        let installed = record::read(&self.folders.install);
        if let Some(record) = &installed {
            update.installed_tag = Some(record.tag.clone());
            update.installed_at = Some(record.installed_at.clone());
            update.backend = Some(record.backend.clone());
            let today = time::OffsetDateTime::from(SystemTime::now()).date();
            update.age_days = update_check::age_days(&record.installed_at, today);
        }
        let looked = tokio::time::timeout(self.update_limit, async {
            let latest = self
                .latest
                .get(force, &self.hold, || self.ask_latest())
                .await;
            let size = match (&latest, &installed) {
                (Ok(release), Some(record)) => self.size_for(release, record).await,
                _ => None,
            };
            (latest, size)
        })
        .await;
        // Past the overall limit, as when GitHub cannot be reached, kept as
        // a failure (OVERNIGHT-DECISIONS.md 186).
        let (latest, size) =
            looked.unwrap_or_else(|_| (self.latest.keep(Err(self.too_late())), None));
        match latest {
            Ok(release) => {
                let installed_tag = installed.as_ref().map_or("", |record| &record.tag);
                update.update_available =
                    update_check::update_available(installed_tag, &release.tag_name);
                update.stale = update_check::stale(update.update_available, update.age_days);
                update.update_size_bytes = size;
                update.latest_tag = Some(release.tag_name);
            }
            Err(error) => update.error = Some(error),
        }
        update.job = self.job.view();
        update
    }

    /// Why the latest release is not known once the overall limit has
    /// passed: as when GitHub cannot be reached (OVERNIGHT-DECISIONS.md 186).
    fn too_late(&self) -> String {
        format!(
            "cannot reach GitHub (no answer within {} s)",
            self.update_limit.as_secs()
        )
    }

    /// The latest release, from GitHub, noting any rate limit (S-13.9).
    async fn ask_latest(&self) -> Result<Release, String> {
        let github = GitHub::new(
            self.environment.github_api.as_deref(),
            self.environment.token.as_deref(),
        )?
        .with_hold(self.hold.clone());
        github.latest().await
    }

    /// The download size of the build S-13.7 picks from `release` for the
    /// backend `record` names; `None` when there is none. The hardware look
    /// is the one kept for this run (`hardware::once`, OVERNIGHT-DECISIONS.md
    /// 188).
    async fn size_for(&self, release: &Release, record: &Record) -> Option<u64> {
        let backend = BACKENDS
            .into_iter()
            .find(|backend| *backend == record.backend)?;
        let tools = self.environment.tools.clone();
        let hardware = tokio::task::spawn_blocking(move || hardware::once(&tools))
            .await
            .ok()?;
        let choice = Choice {
            backend,
            automatic: false,
        };
        pick(release, choice, &hardware, Platform::this())
            .ok()
            .map(|picked| size::download_bytes(&picked))
    }
}

#[cfg(test)]
#[path = "manage-tests.rs"]
mod tests;
