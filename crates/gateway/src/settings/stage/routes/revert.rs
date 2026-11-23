//! `POST /admin/config-revert` (S-2.10): deletes the staged edit. The
//! route is signed up in `stage/routes.rs`; its work is here, to keep that
//! file under 500 lines.

use std::sync::Arc;
use std::time::Instant;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Serialize;

use super::{DISK_WAIT, late, ok, server_error, texts};
use crate::http::Gate;
use crate::http::registry::Credential;
use crate::settings::change_log::Action;
use crate::settings::lock::Late;
use crate::settings::revision;
use crate::settings::stage::review::{self, by::By};
use crate::settings::stage::{files, routes::not_set_up};

/// `POST /admin/config-revert`'s answer (S-2.10).
#[derive(Serialize, JsonSchema)]
pub(crate) struct RevertAnswer {
    /// Each staged file deleted; empty when nothing was staged.
    reverted: Vec<String>,
    /// The settings' revision after this revert (E-1.1).
    revision: String,
}

/// `POST /admin/config-revert` (S-2.10).
pub(super) fn post_revert(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let view = Arc::clone(&gate.view);
        let Some(staging) = view.staging().cloned() else {
            return not_set_up();
        };
        let parts = request.into_parts().0;
        let caller = By::of(parts.extensions.get::<Credential>());
        // A revert needs no revision, but one sent is checked (E-1.2).
        let asked = match revision::asked(&parts, false) {
            Ok(asked) => asked,
            Err(error) => return error.structured().into_response(),
        };
        let deadline = Instant::now() + DISK_WAIT;
        // A stale revision cancels no apply either: it is checked before
        // the cancel, and again under the lock.
        if let Some(asked) = asked.as_deref()
            && let Some(answer) = stale_now(&view, asked).await
        {
            return answer;
        }
        let settings_file = view.settings_file().to_path_buf();
        // A revert during an apply cancels the apply first (S-2.9).
        view.edits().cancel_applies();
        let checked = Arc::clone(&view);
        let running_profile = gate.profiles.running().map(str::to_owned);
        let work = move || {
            checked.notice_hand_edits();
            revision::check(asked.as_deref(), &checked.revision()).map_err(Err)?;
            if Instant::now() >= deadline {
                return Err(Ok(
                    "it did not start in time; nothing was deleted".to_owned()
                ));
            }
            // What the revert drops (E-1.19).
            let dropped =
                review::pending_now(&checked, &staging, running_profile.as_deref(), &|| {})
                    .map_or_default(|pending| pending.changes);
            let reverted = files::revert(&settings_file, &staging.store).map_err(Ok)?;
            if !reverted.is_empty() {
                checked.log_change(Action::Revert, &caller, &dropped);
            }
            Ok((reverted, checked.revision()))
        };
        match view.edits().run(DISK_WAIT, work).await {
            Ok(Ok((reverted, revision))) => {
                if !reverted.is_empty() {
                    tracing::info!("reverted the staged settings edit");
                }
                ok(&RevertAnswer {
                    reverted: texts(reverted),
                    revision,
                })
            }
            Ok(Err(Err(error))) => error.structured().into_response(),
            Ok(Err(Ok(reason))) => server_error("config_write_error", &reason, reason.clone()),
            Err(why) => late("reverting the staged edit", &why),
        }
    })
}

/// The refusal's answer when `asked` is not the revision now (E-1.2),
/// read without the edit lock, or when it cannot be read in time; `None`
/// when it is current.
async fn stale_now(view: &Arc<crate::settings::view::View>, asked: &[String]) -> Option<Response> {
    let read = Arc::clone(view);
    let now = tokio::time::timeout(
        DISK_WAIT,
        tokio::task::spawn_blocking(move || read.revision()),
    )
    .await;
    match now {
        Ok(Ok(now)) => revision::check(Some(asked), &now)
            .err()
            .map(|error| error.structured().into_response()),
        Ok(Err(error)) => Some(late(
            "reverting the staged edit",
            &Late::Stopped(error.to_string()),
        )),
        Err(_) => Some(late("reverting the staged edit", &Late::TimedOut)),
    }
}
