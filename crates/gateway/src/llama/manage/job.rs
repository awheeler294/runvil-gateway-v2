//! The llama.cpp job (S-13.26): one at a time, shared by installs
//! (automatic or from the install route), updates and switches, and shown
//! in `GET /admin/llama/update` and `GET /admin/llama/backend`. `idle` with nulls before the first job;
//! `progress` goes from 0 to 0.9 while downloading (by bytes), 0.9
//! unpacking, 0.95 trying, 0.98 putting in place and 1.0 done; `phase` and
//! `message` follow the install's steps (S-13.16).

use std::sync::Arc;
use std::time::SystemTime;

use schemars::JsonSchema;
use serde::Serialize;
use tokio::sync::watch;

use crate::llama::record::utc_seconds;

/// The progress while unpacking.
pub(crate) const UNPACKING: f64 = 0.9;
/// The progress while trying the new build.
pub(crate) const TRYING: f64 = 0.95;
/// The progress while putting it in place.
pub(crate) const PLACING: f64 = 0.98;
/// The progress once done.
pub(crate) const DONE: f64 = 1.0;

/// The progress while downloading: 0 to 0.9 by `done` bytes of `total`.
pub(crate) fn downloading(done: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let permille = u128::from(done.min(total)) * 900 / u128::from(total);
    f64::from(u32::try_from(permille).unwrap_or(900)) / 1000.0
}

/// The job's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum JobState {
    /// No job yet.
    #[default]
    Idle,
    /// Running.
    Running,
    /// Ended well.
    Success,
    /// Ended with an error.
    Error,
}

/// What the job does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Operation {
    /// An install (automatic or from the install route).
    Install,
    /// An update (S-13.25).
    Update,
    /// A switch (S-13.32).
    Switch,
}

/// The job as the routes show it (S-13.26).
#[derive(Debug, Clone, PartialEq, Default, Serialize, JsonSchema)]
#[schemars(rename = "LlamaJob")]
pub(crate) struct View {
    /// `idle`, `running`, `success` or `error`.
    pub(crate) state: JobState,
    /// `install`, `update` or `switch`; null before the first job.
    pub(crate) operation: Option<Operation>,
    /// The backend asked for (`auto` for the automatic choice).
    pub(crate) requested_backend: Option<String>,
    /// The step now, or how the job ended, in words for people.
    pub(crate) message: Option<String>,
    /// The release installed before the job.
    pub(crate) from_tag: Option<String>,
    /// The release installed by the job, once it succeeded.
    pub(crate) to_tag: Option<String>,
    /// Whether loaded models must be loaded again to use the new build.
    pub(crate) reload_required: Option<bool>,
    /// Why the job failed.
    pub(crate) error: Option<String>,
    /// From 0 to 1.
    pub(crate) progress: Option<f64>,
    /// The install's step.
    pub(crate) phase: Option<String>,
    /// When it started, UTC.
    pub(crate) started_at: Option<String>,
    /// When it ended, UTC.
    pub(crate) finished_at: Option<String>,
    /// Whether it is the automatic first install (S-13.41); not shown.
    #[serde(skip)]
    pub(crate) automatic: bool,
    /// Whether new loads of local models are refused while it runs: an
    /// update or switch stopping models and installing (S-13.27); not
    /// shown.
    #[serde(skip)]
    pub(crate) refusing_loads: bool,
    /// Counts the jobs begun, so a guard armed for one job never ends a
    /// later one; not shown.
    #[serde(skip)]
    pub(crate) number: u64,
}

/// How a job starts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Start<'a> {
    /// What it does.
    pub(crate) operation: Operation,
    /// The backend asked for.
    pub(crate) requested_backend: Option<&'a str>,
    /// The release installed before it.
    pub(crate) from_tag: Option<&'a str>,
    /// Whether it is the automatic first install.
    pub(crate) automatic: bool,
}

/// The job's message and error when the request that started an update
/// or switch ended before the change began (S-13.34).
pub(crate) const DROPPED: &str = "The request that started this llama.cpp change ended before the change began; nothing was installed.";

/// The one llama.cpp job; clones share it.
#[derive(Debug, Clone)]
pub(crate) struct Job(Arc<watch::Sender<View>>);

impl Default for Job {
    fn default() -> Self {
        Self(Arc::new(watch::Sender::new(View::default())))
    }
}

/// Now, UTC, as the job shows it.
fn now() -> Option<String> {
    utc_seconds(SystemTime::now()).ok()
}

impl Job {
    /// The job now.
    pub(crate) fn view(&self) -> View {
        self.0.borrow().clone()
    }

    /// A receiver that hears of each change.
    pub(crate) fn changes(&self) -> watch::Receiver<View> {
        self.0.subscribe()
    }

    /// Whether the automatic first install is running (S-13.41).
    pub(crate) fn automatic_install_running(&self) -> bool {
        let view = self.0.borrow();
        view.automatic && view.state == JobState::Running
    }

    /// Starts a job as `start` says; `false`, changing nothing, while
    /// another runs (one at a time).
    pub(crate) fn begin(&self, start: Start<'_>) -> bool {
        self.0.send_if_modified(|view| {
            if view.state == JobState::Running {
                return false;
            }
            *view = View {
                number: view.number.wrapping_add(1),
                state: JobState::Running,
                operation: Some(start.operation),
                requested_backend: start.requested_backend.map(str::to_owned),
                from_tag: start.from_tag.map(str::to_owned),
                progress: Some(0.0),
                started_at: now(),
                automatic: start.automatic,
                ..View::default()
            };
            true
        })
    }

    /// New loads of local models are refused until the running job ends
    /// (S-13.27).
    pub(crate) fn refuse_loads(&self) {
        self.0.send_if_modified(|view| {
            if view.state != JobState::Running {
                return false;
            }
            view.refusing_loads = true;
            true
        });
    }

    /// Whether new loads of local models are refused now (S-13.27).
    pub(crate) fn loads_refused(&self) -> bool {
        let view = self.0.borrow();
        view.refusing_loads && view.state == JobState::Running
    }

    /// The running job says `message`, and, when given, that `from_tag` is
    /// the release installed before it (S-13.32's steps).
    pub(crate) fn say(&self, message: &str, from_tag: Option<&str>) {
        self.0.send_if_modified(|view| {
            if view.state != JobState::Running {
                return false;
            }
            view.message = Some(message.to_owned());
            if let Some(from_tag) = from_tag {
                view.from_tag = Some(from_tag.to_owned());
            }
            true
        });
    }

    /// A switch's refusal `message` ends the running job (S-13.32): as
    /// `success` with progress 1 when `selected` (the build asked for is
    /// already the one in use), otherwise as `error`; either way `message`
    /// and `error` both hold the refusal's message, as the spec says.
    pub(crate) fn refuse(&self, message: &str, selected: bool) {
        self.end(|view| {
            view.message = Some(message.to_owned());
            view.error = Some(message.to_owned());
            if selected {
                view.state = JobState::Success;
                view.progress = Some(DONE);
            } else {
                view.state = JobState::Error;
            }
        });
    }

    /// The running job failed with `error` before any model was stopped,
    /// saying `message`: nothing needs loading again (S-13.33).
    pub(crate) fn fail_before_stopping(&self, message: &str, error: &str) {
        self.end(|view| {
            view.state = JobState::Error;
            view.message = Some(message.to_owned());
            view.error = Some(error.to_owned());
            view.reload_required = Some(false);
        });
    }

    /// Ends the running job with [`DROPPED`] when what this gives is
    /// dropped before it is disarmed: the request that started the change
    /// went away (S-13.34).
    pub(crate) fn end_if_dropped(&self) -> Armed {
        let number = self.0.borrow().number;
        Armed(Some((self.clone(), number)))
    }

    /// The running job is at `phase`, saying `message`, `progress` done.
    pub(crate) fn step(&self, phase: &str, message: String, progress: f64) {
        self.0.send_if_modified(|view| {
            if view.state != JobState::Running {
                return false;
            }
            view.phase = Some(phase.to_owned());
            view.message = Some(message);
            view.progress = Some(progress);
            true
        });
    }

    /// The running job succeeded, installing `to_tag`.
    pub(crate) fn succeed(&self, to_tag: &str, reload_required: bool, message: String) {
        self.end(|view| {
            view.state = JobState::Success;
            view.to_tag = Some(to_tag.to_owned());
            view.reload_required = Some(reload_required);
            view.message = Some(message);
            view.progress = Some(DONE);
            view.phase = Some("done".to_owned());
        });
    }

    /// The running job failed with `error`, saying `message`.
    pub(crate) fn fail(&self, message: &str, error: &str) {
        self.end(|view| {
            view.state = JobState::Error;
            view.message = Some(message.to_owned());
            view.error = Some(error.to_owned());
        });
    }

    /// Ends the running job as `how` says, setting `finished_at`.
    fn end(&self, how: impl FnOnce(&mut View)) {
        let number = self.0.borrow().number;
        self.end_numbered(number, how);
    }

    /// [`Job::end`], only when the running job is job `number`.
    fn end_numbered(&self, number: u64, how: impl FnOnce(&mut View)) {
        self.0.send_if_modified(|view| {
            if view.state != JobState::Running || view.number != number {
                return false;
            }
            how(view);
            view.finished_at = now();
            true
        });
    }
}

/// Ends the job with [`DROPPED`] when dropped, unless disarmed (S-13.34).
#[derive(Debug)]
#[must_use = "dropping it at once ends the job"]
pub(crate) struct Armed(Option<(Job, u64)>);

impl Armed {
    /// The change has begun, or the job has ended otherwise: dropping no
    /// longer ends it.
    pub(crate) fn disarm(mut self) {
        self.0 = None;
    }
}

impl Drop for Armed {
    fn drop(&mut self) {
        if let Some((job, number)) = self.0.take() {
            job.end_numbered(number, |view| {
                view.state = JobState::Error;
                view.message = Some(DROPPED.to_owned());
                view.error = Some(DROPPED.to_owned());
            });
        }
    }
}

#[cfg(test)]
#[path = "job-tests.rs"]
mod tests;
