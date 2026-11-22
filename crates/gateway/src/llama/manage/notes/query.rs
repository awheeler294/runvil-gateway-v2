//! The release notes' query (S-13.28): `force_refresh`, and the optional
//! `installed_tag` and `latest_tag`.
//!
//! `force_refresh` takes exactly the words S-13.28 lists, in any letter
//! case: `true`/`false`, `1`/`0`, `yes`/`no`, `on`/`off`, `t`/`f`, `y`/`n`;
//! left out, it is false. A tag may be at most [`MAX_TAG`] characters; an
//! empty tag counts as not given.

use crate::auth::{decode, query_value};
use crate::http::error::ApiError;

/// The most characters a tag in the query may have.
pub(crate) const MAX_TAG: usize = 200;

/// What the query asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Asked {
    /// Whether to read the releases again (at most every 30 seconds).
    pub(crate) force: bool,
    /// The installed release, as the caller knows it.
    pub(crate) installed_tag: Option<String>,
    /// The newest release to list up to, as the caller knows it.
    pub(crate) latest_tag: Option<String>,
}

/// The query `query`, checked in order: `force_refresh`, `installed_tag`,
/// `latest_tag`.
pub(crate) fn parse(query: &str) -> Result<Asked, ApiError> {
    let force = match query_value(query, "force_refresh") {
        None if !named(query, "force_refresh") => false,
        None => return Err(bad_force()),
        Some(value) => flag(&value).ok_or_else(bad_force)?,
    };
    Ok(Asked {
        force,
        installed_tag: tag(query, "installed_tag")?,
        latest_tag: tag(query, "latest_tag")?,
    })
}

/// S-13.28's refusal of a `force_refresh` that is not one of its words.
fn bad_force() -> ApiError {
    ApiError::malformed("force_refresh: must be true or false").with_param("force_refresh")
}

/// The word `value` as a yes or no (S-13.28's list, any letter case).
fn flag(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" | "t" | "y" => Some(true),
        "false" | "0" | "no" | "off" | "f" | "n" => Some(false),
        _ => None,
    }
}

/// Whether `query` has a field called `name`, whatever its value.
fn named(query: &str, name: &str) -> bool {
    query.split('&').any(|field| {
        let found = field.split_once('=').map_or(field, |(found, _)| found);
        decode(found).as_deref() == Some(name)
    })
}

/// The tag `name` in `query`: `None` when left out or empty; refused when
/// longer than [`MAX_TAG`] characters.
fn tag(query: &str, name: &'static str) -> Result<Option<String>, ApiError> {
    match query_value(query, name) {
        Some(value) if value.chars().count() > MAX_TAG => Err(ApiError::malformed(format!(
            "{name}: must be at most {MAX_TAG} characters"
        ))
        .with_param(name)),
        Some(value) if value.is_empty() => Ok(None),
        given => Ok(given),
    }
}

#[cfg(test)]
#[path = "query-tests.rs"]
mod tests;
