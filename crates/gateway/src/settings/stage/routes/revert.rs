//! `POST /admin/config-revert` (S-2.10): deletes the staged edit. The
//! route is signed up in `stage/routes.rs`; its work is here, to keep that
//! file under 500 lines. A named key whose scope is below `admin` reverts
//! only when every staged change is its own (E-3.6, proposed decision 5),
//! and never cancels an apply.

use std::sync::Arc;
use std::time::Instant;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Serialize;

use super::{DISK_WAIT, late, ok, server_error, texts};
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::settings::change_log::Action;
use crate::settings::lock::Late;
use crate::settings::revision;
use crate::settings::stage::review::rows::Change;
use crate::settings::stage::review::{self, by::By};
use crate::settings::stage::{files, routes::not_set_up};
use axum::http::StatusCode;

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
        let caller = By::of(&parts.extensions);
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
        // A revert during an apply cancels the apply first (S-2.9), but a
        // key that reverts only its own changes cancels nothing (E-3.6).
        let own_only = caller.reverts_only_its_own();
        if !own_only {
            view.edits().cancel_applies();
        }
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
            let pending =
                review::pending_now(&checked, &staging, running_profile.as_deref(), &|| {});
            let dropped = match pending {
                Ok(pending) => pending.changes,
                // Who staged what must be known to let such a key revert.
                Err(why) if own_only => return Err(Ok(why)),
                Err(_) => Vec::new(),
            };
            if own_only && staged_by_others(&dropped, &caller) {
                return Err(Err(others_refusal()));
            }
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

/// Whether any of `changes` was staged by someone other than `caller`
/// (by a named key's id; a change credited to no one counts as someone
/// else's), so `caller`, a key that reverts only its own changes, may not
/// revert (E-3.6).
fn staged_by_others(changes: &[Change], caller: &By) -> bool {
    changes.iter().any(|change| {
        !change
            .staged_by
            .as_ref()
            .is_some_and(|by| by.same_key(caller))
    })
}

/// 409 `config_staged_by_others` (E-3.6): nothing is reverted.
fn others_refusal() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        ErrorType::InvalidRequest,
        "config_staged_by_others",
        "Some staged changes were made by someone else: ask the owner to review or revert them.",
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{By, Change, staged_by_others};
    use crate::http::key::{KeyId, KeyName};
    use crate::http::registry::{Credential, Scope};
    use crate::settings::stage::review::by::Kind;
    use crate::settings::view::entries::Applies;

    fn named(id: &[u8; 16], name: &str) -> By {
        let mut extensions = axum::http::Extensions::new();
        extensions.insert(Credential::NamedKey(KeyId(*id), Scope::Stage));
        extensions.insert(KeyName(name.to_owned()));
        By::of(&extensions)
    }

    fn by(staged_by: Option<By>) -> Change {
        let mut change = Change::new(
            "local.max_queue",
            (json!(1), json!(2)),
            Applies::Apply,
            false,
        );
        change.staged_by = staged_by;
        change
    }

    #[test]
    fn e3_6_a_stage_key_reverts_only_when_every_change_is_its_own() {
        let agent = named(b"0123456789abcdef", "agent");
        // The same key under another name is still the same key.
        let renamed = named(b"0123456789abcdef", "renamed");
        let other = named(b"fedcba9876543210", "agent");
        assert!(!staged_by_others(&[], &agent));
        assert!(!staged_by_others(
            &[by(Some(renamed.clone())), by(Some(agent.clone()))],
            &agent
        ));
        for someone in [
            Some(other),
            Some(By::kind(Kind::Page)),
            Some(By::kind(Kind::GatewayKey)),
            None,
        ] {
            let changes = [by(Some(agent.clone())), by(someone.clone())];
            assert!(staged_by_others(&changes, &agent), "{someone:?}");
        }
    }
}
