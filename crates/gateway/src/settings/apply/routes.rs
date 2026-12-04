//! `POST /admin/config-apply` (S-2.9, part 26e). This computer only, with
//! the key or the sign-in cookie (C-10.4); the cross-site check covers it
//! (S-3.18). It takes no body. It runs one at a time with staging,
//! reviewing and reverting, within its time limit (decision 13); past it,
//! nothing is written. An edit that turns the public address on is
//! applied only from the Settings page with its sign-in cookie, and the
//! address starts before anything is written (S-3.21, [`tunnel_first`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;

use super::{APPLYING, Applied, Job, Refusal, Running, apply, effects, write};
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::http::registry::operation::{Answer, Applies, Content, Marks, Operation, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::progress::queue::Slot;
use crate::settings::change_log::Action;
use crate::settings::lock::{Edits, Late};
use crate::settings::revision;
use crate::settings::stage::Place;
use crate::settings::stage::review::by::{By, Kind};
use crate::settings::stage::routes::{late, not_set_up, ok, server_error};

/// How long an apply may take, waiting for another edit included: its
/// checks parse every chat template the edit changes (S-11.20).
pub(crate) const APPLY_WAIT: Duration = Duration::from_secs(60);

/// How long before the request gives up an apply must have begun writing,
/// so a write never follows a "did not finish in time" answer.
const WRITE_MARGIN: Duration = Duration::from_secs(5);

/// When an apply asked for at `asked` must have begun writing.
pub(crate) fn write_deadline(asked: Instant) -> Instant {
    asked + APPLY_WAIT.saturating_sub(WRITE_MARGIN)
}

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static APPLY: Route = Route {
    method: "POST",
    pattern: "/admin/config-apply",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Admin,
    handler: post_apply,
    lists_problems: true,
    doc: Operation {
        id: "apply_staged_config",
        description: "Writes the staged edit into the settings file and the saved keys, keeping the owner's comments and layout, after checking it once more against the file on disk now. \
            An edit that no longer passes a check stays staged, as it does when writing fails; with nothing staged it answers applied false. \
            Each change then takes effect as its applies says: reloaded is true when one took effect without a restart, restart_required when one waits for the next start. \
            A loaded model whose settings changed keeps running and shows reload_required until it is loaded again. \
            Send the revision of review_staged_config's answer (?revision= or If-Match), so an edit staged since is never applied unseen; to drop the edit instead, use revert_staged_config.",
        tag: Tag::Settings,
        marks: Marks {
            applies: Applies::AtOnce,
            restart: true,
            destructive: true,
        },
        path: &[],
        query: &[revision::QUERY],
        headers: &[revision::HEADER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The staged edit is applied, or nothing was staged.",
            content: Content::Json {
                schema: schema::<ApplyAnswer>,
                example: include_str!("../examples/apply_staged_config.json"),
            },
        }],
    },
};

/// `POST /admin/config-apply`'s answer (S-2.9).
#[derive(Serialize, JsonSchema)]
pub(crate) struct ApplyAnswer {
    /// False when nothing was staged (then nothing happened).
    applied: bool,
    /// Whether any change took effect at once.
    reloaded: bool,
    /// Whether a change takes effect only at the next start.
    restart_required: bool,
    /// The settings' revision after this apply (E-1.1).
    revision: String,
}

impl ApplyAnswer {
    /// The answer for `applied`, at `revision`.
    fn new(applied: Applied, revision: String) -> Self {
        Self {
            applied: applied.applied,
            reloaded: applied.reloaded,
            restart_required: applied.restart_required,
            revision,
        }
    }
}

/// The apply's check just before writing: a revert since `ticket` cancels
/// it; else the queue's one decision is taken (S-18.36), so a queue cancel
/// answers true only if it came first. Whether the apply is cancelled.
fn last_check(queued: &Slot, edits: &Edits, ticket: u64) -> bool {
    edits.cancelled_since(ticket) || !queued.commit()
}

/// `POST /admin/config-apply` (S-2.9).
fn post_apply(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return not_set_up();
        };
        let parts = request.into_parts().0;
        let caller = By::of(&parts.extensions);
        // Only what the applier reviewed is applied (E-1.2, E-1.16).
        let asked = match revision::asked(&parts, true) {
            Ok(asked) => asked,
            Err(error) => return error.structured().into_response(),
        };
        let settings_file = view.settings_file().to_path_buf();
        let progress = gate.progress.clone();
        let edits = view.edits().clone();
        // A revert or a queue cancel from here on cancels this apply (S-2.9),
        // which waits in the command queue for its turn (S-18.36).
        let ticket = edits.ticket();
        let queued = (progress.queue()).add(APPLYING, crate::progress::Kind::Apply, false);
        let deadline = write_deadline(Instant::now());
        let running_profile = gate.profiles.running().map(str::to_owned);
        let runtime = tokio::runtime::Handle::current();
        let services = Arc::clone(&gate);
        let checked = Arc::clone(&view);
        let work = move || {
            // Under the lock, so nothing is staged between the check and
            // the apply.
            queued.start();
            checked.notice_hand_edits();
            revision::check(asked.as_deref(), &checked.revision()).map_err(Err)?;
            let var = |name: &str| std::env::var(name).ok();
            let var_os = |name: &str| std::env::var_os(name);
            let cancelled = || last_check(&queued, &edits, ticket);
            let running = staging.live.get();
            let entries = services.view.report().settings(&var_os);
            let started = AtomicBool::new(false);
            let first = |staged: &crate::settings::Settings| {
                let owner = caller.kind == Kind::Page;
                tunnel_first(&services, &runtime, (staged, &running), owner, &started)
            };
            let outcome = apply(
                &Job {
                    place: Place {
                        settings_file: &settings_file,
                        store: &staging.store,
                        places: &staging.places,
                        var: &var,
                        var_os: &var_os,
                        deadline: Some(deadline),
                    },
                    progress: &progress,
                    secrets: &staging.secrets,
                    cancelled: &cancelled,
                    running: Some(Running {
                        settings: &running,
                        entries: &entries,
                        state_file: &staging.state_file,
                        profile: running_profile.as_deref(),
                        first: &first,
                    }),
                },
                &write::go,
            );
            // Nothing was written: a public address this apply started stops.
            if outcome.is_err() && started.load(Ordering::SeqCst) {
                services.tunnel.stop();
            }
            let outcome = outcome.map_err(Ok)?;
            // Step 4, under the lock, so the next edit sees it in effect; the
            // removed entries' unloads start here, so a request that stops
            // waiting cannot drop them (S-10.27).
            let effects = outcome
                .settings
                .map_or_else(effects::Effects::default, |settings| {
                    effects::take_effect(&services, &staging.live, settings, &staging.secrets)
                });
            for name in effects.removed {
                let loads = Arc::clone(&services.loads);
                drop(runtime.spawn(async move { loads.unload_removed(&name).await }));
            }
            // A replaced embedding helper is unloaded, even mid-reply.
            if let Some(name) = effects.helper {
                let loads = Arc::clone(&services.loads);
                drop(runtime.spawn(async move { loads.unload_replaced_helper(&name).await }));
            }
            // A new scan folder's models are found at once, a removed
            // one's dropped once they answer nothing (S-19.15, S-19.2).
            if effects.scan_changed {
                let library = Arc::clone(&services.library);
                drop(runtime.spawn(library.follow_scan_change()));
            }
            if outcome.applied.applied {
                checked.log_change(Action::Apply, &caller, &outcome.changes);
            }
            Ok((outcome.applied, checked.revision()))
        };
        match view.edits().run(APPLY_WAIT, work).await {
            Ok(Ok((applied, revision))) => {
                if applied.applied {
                    tracing::info!(
                        "applied the staged settings edit (reloaded: {}, restart required: {})",
                        applied.reloaded,
                        applied.restart_required
                    );
                }
                ok(&ApplyAnswer::new(applied, revision))
            }
            Ok(Err(Err(error))) => error.structured().into_response(),
            Ok(Err(Ok(refusal))) => refused(refusal),
            Err(why) => late("applying the settings edit", &why),
        }
    })
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;

/// The answer for `refusal` (S-2.9): in each case nothing was written and
/// the edit stays staged. A 4xx lists its problems (E-1.5).
fn refused(refusal: Refusal) -> Response {
    match refusal {
        Refusal::Rejected(refused) => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorType::InvalidRequest,
            "config_write_rejected",
            refused.message,
        )
        .with_errors(refused.errors)
        .into_response(),
        Refusal::Unreadable(reason) => server_error(
            "config_read_error",
            &format!("the settings file cannot be read for applying: {reason}"),
            "the settings file cannot be read; the Gateway's log says why",
        ),
        Refusal::Pending(reason) => crate::settings::stage::routes::pending_error(&reason),
        Refusal::NotWritten(reason) => server_error(
            "config_write_error",
            &reason,
            format!("the settings were not changed: {reason}"),
        ),
        Refusal::Changed(message) => ApiError::new(
            StatusCode::CONFLICT,
            ErrorType::InvalidRequest,
            "config_file_changed",
            message,
        )
        .structured()
        .into_response(),
        Refusal::Cancelled => ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorType::Server,
            "apply_cancelled",
            "the apply was cancelled before anything was written; the edit is still staged",
        )
        .into_response(),
        Refusal::Late => late("applying the settings edit", &Late::TimedOut),
        Refusal::SignInRequired => ApiError::tunnel_owner_only().structured().into_response(),
        Refusal::ReloadFailed(reason) => {
            server_error("apply_reload_failed", &reason, reason.clone())
        }
    }
}

/// Step 2 for the public address (S-3.21): when the staged settings
/// `staged` have it on and it is not running (`running` being the
/// settings in effect), an edit that turns it on needs the sign-in cookie
/// (`owner`), and it is started now, so a failure writes nothing;
/// `started` then says so. A key leaves one that failed as it is: only the
/// owner starts it again.
fn tunnel_first(
    gate: &Arc<Gate>,
    runtime: &tokio::runtime::Handle,
    (staged, running): (&crate::settings::Settings, &crate::settings::Settings),
    owner: bool,
    started: &AtomicBool,
) -> Result<(), Refusal> {
    if !staged.public_tunnel || gate.tunnel.is_up() {
        return Ok(());
    }
    if !owner {
        return if running.public_tunnel {
            Ok(())
        } else {
            Err(Refusal::SignInRequired)
        };
    }
    runtime.block_on(gate.tunnel.start(gate)).map_err(|why| {
        Refusal::ReloadFailed(format!("the public address could not start: {why}"))
    })?;
    started.store(true, Ordering::SeqCst);
    Ok(())
}
