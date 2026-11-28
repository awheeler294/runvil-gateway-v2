//! The one way a staging write runs (S-2.7, E-1.6): `PUT /admin/config`
//! and every resource route ([`crate::settings::resources`]) stage through
//! it. Under the one edit lock, a hand edit is noticed, the revision is
//! checked (E-1.2), the body is made from the settings as they are then,
//! and it is staged as `PUT /admin/config` stages a document (every check,
//! the files written, who staged what) or, for a dry run, only checked
//! (E-1.4); a staged write is logged (E-1.19). Split from
//! `stage/routes.rs` to keep it under 500 lines.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use axum::response::Response;

use super::{late, not_set_up, server_error};
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorItem, ErrorType};
use crate::settings::change_log::Action;
use crate::settings::lock::Late;
use crate::settings::problem::Refused;
use crate::settings::revision;
use crate::settings::stage::dry_run::{self, Asked, DryRun};
use crate::settings::stage::review::by::By;
use crate::settings::stage::review::{self, Review};
use crate::settings::stage::{Imported, Place, Refusal, import_as, keys_sent, stage_as};
use crate::settings::view::{Staging, View};

/// How long staging may take, waiting for another edit included: its
/// checks parse every chat template it changes (S-11.20).
pub(crate) const STAGE_WAIT: Duration = Duration::from_secs(60);

/// What a staging write did.
pub(crate) enum Outcome {
    /// The staged files written, and for an import what it left out or
    /// kept (E-1.21).
    Staged(Vec<PathBuf>, Option<Imported>),
    /// A dry run's rows (E-1.4).
    DryRun(DryRun),
}

/// A staging write done: what it did, the revision after it (unchanged by
/// a dry run) and, for a write that staged, what `after` made under the
/// same lock.
pub(crate) struct Done<T> {
    /// What it did.
    pub(crate) outcome: Outcome,
    /// The settings' revision after it (E-1.1).
    pub(crate) revision: String,
    /// What `after` made once the write staged; `None` for a dry run.
    pub(crate) after: Option<T>,
}

/// Why a staging write gave no [`Done`].
#[derive(Debug)]
pub(crate) enum Failed {
    /// Staging refused it (S-2.7).
    Refused(Refusal),
    /// A refusal before staging: the revision (E-1.2), or the body made.
    Api(ApiError),
    /// The work gave no answer in time.
    Late(Late),
    /// The Gateway runs without the staged files (tests of other routes).
    NotSetUp,
}

impl Failed {
    /// This refusal with each problem's pointer under `from` moved to the
    /// body as the route took it (`from` taken off); a problem elsewhere
    /// is about the request as a whole (`""`; decision 414).
    #[must_use]
    pub(crate) fn repointed(self, from: &str) -> Self {
        self.repointed_by(&|pointer| match pointer.strip_prefix(from) {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => rest.to_owned(),
            _ => String::new(),
        })
    }

    /// This refusal with each problem's pointer replaced by what `moved`
    /// makes of it (E-1.5).
    #[must_use]
    pub(crate) fn repointed_by(mut self, moved: &dyn Fn(&str) -> String) -> Self {
        if let Self::Refused(Refusal::Rejected(refused) | Refusal::SetByEnvironment(refused)) =
            &mut self
        {
            for item in &mut refused.errors {
                item.pointer = moved(&item.pointer);
            }
        }
        if let Self::Refused(Refusal::KeysNotAllowed(pointers)) = &mut self {
            for pointer in pointers {
                *pointer = moved(pointer);
            }
        }
        self
    }

    /// The answer for this failure; a 4xx lists its problems (E-1.5).
    pub(crate) fn into_response(self) -> Response {
        match self {
            Self::Refused(refusal) => refused(refusal),
            Self::Api(error) => error.structured().into_response(),
            Self::Late(why) => late("staging the settings edit", &why),
            Self::NotSetUp => not_set_up(),
        }
    }
}

/// The answer for `refusal` (S-2.7); a 4xx lists its problems (E-1.5).
fn refused(refusal: Refusal) -> Response {
    let unprocessable = |code: &'static str, refused: Refused| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorType::InvalidRequest,
            code,
            refused.message,
        )
        .with_errors(refused.errors)
        .into_response()
    };
    match refusal {
        Refusal::Malformed(message) => ApiError::malformed(message).structured().into_response(),
        Refusal::Rejected(refused) => unprocessable("config_write_rejected", refused),
        Refusal::SetByEnvironment(refused) => unprocessable("set_by_environment", refused),
        Refusal::Unreadable(reason) => server_error(
            "config_read_error",
            &format!("the settings file cannot be read for staging: {reason}"),
            "the settings file cannot be read; the Gateway's log says why",
        ),
        Refusal::Late => late("staging the settings edit", &Late::TimedOut),
        Refusal::KeysNotAllowed(pointers) => {
            let items = pointers
                .into_iter()
                .map(|pointer| {
                    let message = crate::http::error::KEYS_NOT_ALLOWED.to_owned();
                    ErrorItem::new(pointer, message, Some(keys_sent::HINT))
                })
                .collect();
            ApiError::keys_not_allowed()
                .with_errors(items)
                .into_response()
        }
        Refusal::NotWritten(reason) => server_error(
            "config_write_error",
            &reason,
            format!("the staged edit could not be saved: {reason}"),
        ),
        Refusal::SignInRequired => ApiError::tunnel_owner_only().structured().into_response(),
    }
}

/// Runs a staging write asked as `asked` by `caller`: under the edit lock
/// (nothing changes between the check and the write), notices a hand
/// edit, checks the revision, makes the body with `make` from the
/// settings as they are then (a document as `PUT /admin/config` takes),
/// and stages it, or checks it only for a dry run. A write that staged is
/// logged (E-1.19), then `after` runs, still under the lock, with the
/// profile running.
pub(crate) async fn staging_write<T, M, A>(
    gate: &Arc<Gate>,
    (asked, caller): (Asked, By),
    make: M,
    after: A,
) -> Result<Done<T>, Failed>
where
    T: Send + 'static,
    M: FnOnce(&View, &Staging) -> Result<Vec<u8>, ApiError> + Send + 'static,
    A: FnOnce(&View, &Staging, Option<&str>) -> T + Send + 'static,
{
    let view = Arc::clone(&gate.view);
    let Some(staging) = view.staging().cloned() else {
        return Err(Failed::NotSetUp);
    };
    let settings_file = view.settings_file().to_path_buf();
    // Past this, the work gives up before writing (S-2.7: a request that
    // timed out stages nothing).
    let deadline = Instant::now() + STAGE_WAIT;
    let checked = Arc::clone(&view);
    let running_profile = gate.profiles.running().map(str::to_owned);
    let Asked {
        dry_run: trying,
        import,
        revision: asked,
    } = asked;
    let ran = view
        .edits()
        .run(STAGE_WAIT, move || {
            checked.notice_hand_edits();
            let now = checked.revision();
            revision::check(asked.as_deref(), &now).map_err(Failed::Api)?;
            let body = make(&checked, &staging).map_err(Failed::Api)?;
            let var = |name: &str| std::env::var(name).ok();
            let var_os = |name: &str| std::env::var_os(name);
            let place = Place {
                settings_file: &settings_file,
                store: &staging.store,
                places: &staging.places,
                var: &var,
                var_os: &var_os,
                deadline: Some(deadline),
            };
            if trying {
                // Nothing is written: the revision stays `now`.
                let running = staging.live.get();
                let entries = checked.report().settings(&var_os);
                let review = Review {
                    settings_file: &settings_file,
                    store: &staging.store,
                    state_file: &staging.state_file,
                    running: running.written.table(),
                    settings: &entries,
                    running_profile: running_profile.as_deref(),
                };
                let run = dry_run::dry_run_as(&place, &body, (&caller, import), &review)
                    .map_err(Failed::Refused)?;
                return Ok(Done {
                    outcome: Outcome::DryRun(run),
                    revision: now,
                    after: None,
                });
            }
            let staged = if import {
                import_as(&place, &body, &caller)
                    .map(|(files, imported)| Outcome::Staged(files, Some(imported)))
            } else {
                stage_as(&place, &body, &caller).map(|files| Outcome::Staged(files, None))
            };
            let outcome = staged.map_err(Failed::Refused)?;
            // The change set as it now stands (E-1.19).
            let rows = review::pending_now(&checked, &staging, running_profile.as_deref(), &|| {});
            let rows = rows.map_or_default(|pending| pending.changes);
            checked.log_change(Action::Stage, &caller, &rows);
            let answered = after(&checked, &staging, running_profile.as_deref());
            Ok(Done {
                outcome,
                revision: checked.revision(),
                after: Some(answered),
            })
        })
        .await;
    ran.map_err(Failed::Late)?
}
