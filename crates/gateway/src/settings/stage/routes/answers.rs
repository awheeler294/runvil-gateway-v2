//! The answers the settings routes share: 200 JSON, the 500s and the
//! answer for work that gave none in time (decision 13). Split from
//! `stage/routes.rs` to keep it under 500 lines.

use std::path::PathBuf;

use axum::http::StatusCode;
use axum::response::Response;
use serde::Serialize;

use crate::http::error::{ApiError, ErrorType, json};
use crate::settings::lock::Late;
use crate::settings::stage::files;

/// The paths as text.
pub(crate) fn texts(paths: Vec<PathBuf>) -> Vec<String> {
    paths
        .into_iter()
        .map(|path| path.display().to_string())
        .collect()
}

/// `value` as a 200 JSON answer.
pub(crate) fn ok(value: &impl Serialize) -> Response {
    json(
        StatusCode::OK,
        serde_json::to_vec(value).unwrap_or_default(),
    )
}

/// A 500 with `code`, for the log `reason` and the answer `message`.
pub(crate) fn server_error(
    code: &'static str,
    reason: &str,
    message: impl Into<String>,
) -> Response {
    tracing::error!("{reason}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        code,
        message,
    )
    .into_response()
}

/// 500 `blocking_task_failed` for `what`, which gave no answer (decision
/// 13).
pub(crate) fn late(what: &str, late: &Late) -> Response {
    let reason = match late {
        Late::TimedOut => "it did not finish in time".to_owned(),
        Late::Stopped(why) => format!("the disk work stopped: {why}"),
    };
    let message = format!("{what} failed: {reason}");
    server_error("blocking_task_failed", &message, message.clone())
}

/// 500 for the edit routes when the Gateway was set up without staging
/// (only in tests of other routes).
pub(crate) fn not_set_up() -> Response {
    server_error(
        "config_write_error",
        "the settings routes were set up without the staged files",
        "settings cannot be staged in this run",
    )
}

/// 500 `pending_config_error` (S-2.8): an incomplete staged edit says so
/// (revert and stage again); a file that cannot be read is named only in
/// the log.
pub(crate) fn pending_error(reason: &str) -> Response {
    let shown = if reason == files::INCOMPLETE {
        files::INCOMPLETE
    } else {
        "a staged settings file cannot be read; the Gateway's log says why"
    };
    server_error("pending_config_error", reason, shown)
}
