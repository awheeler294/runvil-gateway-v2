//! Dry runs of a staging write (E-1.4): `?dry_run=true` makes every check
//! the write makes and answers what the review would show after it
//! (E-1.15), with nothing written, the revision unchanged and nothing
//! logged. A dry run needs no revision, but one sent is checked (E-1.2);
//! its refusals are the write's own.

use axum::http::request::Parts;
use schemars::JsonSchema;
use serde::Serialize;

use super::review::{self, Review, rows::Change};
use super::{Place, Refusal, try_stage};
use crate::http::error::ApiError;
use crate::http::registry::operation::{Parameter, schema};
use crate::settings::revision;
use crate::settings::stage::review::by::By;

/// `?dry_run=` on a staging write (E-1.4), for the OpenAPI document.
pub(crate) const QUERY: Parameter = Parameter {
    name: "dry_run",
    description: "true to make every check and answer the changes the review would then show, staging nothing; a dry run needs no revision, but one sent is checked.",
    required: false,
    schema: schema::<bool>,
    example: "true",
};

/// What a staging write asks for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    /// Whether it is a dry run.
    pub(crate) dry_run: bool,
    /// The revisions it names (E-1.2).
    pub(crate) revision: Option<Vec<String>>,
}

/// What the staging write `parts` asks for: a dry run or not, and the
/// revision, needed unless it is a dry run.
///
/// # Errors
///
/// 400 `malformed_request` when `?dry_run=` is not `true` or `false`; the
/// revision's own refusals (E-1.2).
pub(crate) fn asked(parts: &Parts) -> Result<Asked, ApiError> {
    let query = parts.uri.query().unwrap_or_default();
    let dry_run = match crate::auth::query_value(query, "dry_run").as_deref() {
        None | Some("false") => false,
        Some("true") => true,
        Some(_) => {
            return Err(ApiError::malformed("dry_run must be true or false"));
        }
    };
    // A dry run needs no revision, but one sent is checked (E-1.2).
    Ok(Asked {
        dry_run,
        revision: revision::asked(parts, !dry_run)?,
    })
}

/// What the review would show after a staging write (E-1.4).
#[derive(Debug)]
pub(crate) struct DryRun {
    /// Its rows.
    pub(crate) changes: Vec<Change>,
    /// Whether a change waits for the next start.
    pub(crate) restart_required: bool,
}

/// The answer to a dry run (E-1.4).
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct DryRunAnswer {
    /// Always true: nothing was staged.
    pub(crate) dry_run: bool,
    /// The settings' revision now, unchanged (E-1.1).
    pub(crate) revision: String,
    /// The rows the review would show after the write (E-1.15); keys only
    /// as "***" or null.
    pub(crate) changes: Vec<Change>,
    /// Whether a change would wait for the next start.
    pub(crate) restart_required: bool,
}

/// A dry run of staging `body` for `caller` (E-1.4): every check staging
/// makes, then the review's rows against what runs (`review`), nothing
/// written; or the refusal staging would give.
pub(crate) fn dry_run(
    place: &Place<'_>,
    body: &[u8],
    caller: &By,
    review: &Review<'_>,
) -> Result<DryRun, Refusal> {
    let ready = try_stage(place, body, caller)?;
    let applied = place.store.raw().unwrap_or_default();
    let changes = review::rows_of(
        review,
        &applied,
        (&ready.table, &ready.future),
        Some(&ready.who),
    );
    let restart_required = changes.iter().any(Change::needs_restart);
    Ok(DryRun {
        changes,
        restart_required,
    })
}

#[cfg(test)]
#[path = "dry_run-tests.rs"]
mod tests;
