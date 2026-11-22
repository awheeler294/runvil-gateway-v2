//! Is an update available (S-13.24): the answer of
//! `GET /admin/llama/update`, and its rules.
//!
//! Only the program's own install (`own`, S-13.22) is looked at; for any
//! other source the answer says why not and GitHub is not asked. The
//! installed release comes from the install record; the latest release
//! from GitHub, kept for a day ([`super::cache`]). When that lookup fails,
//! `error` holds the reason and what comes from it (`latest_tag`,
//! `update_available`, `stale`, `update_size_bytes`) stays null or false.

use schemars::JsonSchema;
use serde::Serialize;

use super::job::View;
use crate::llama::github::releases::is_build_tag;

/// `GET /admin/llama/update`'s answer (S-13.24).
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[schemars(rename = "LlamaUpdate")]
pub(crate) struct Check {
    /// Whether the Gateway can update the program in use: only its own
    /// install.
    pub(crate) supported: bool,
    /// Why not, when not supported; else null.
    pub(crate) reason: Option<&'static str>,
    /// Where the program in use came from: `config_file`, `env`, `own`,
    /// `path` or `none`.
    pub(crate) source: &'static str,
    /// Always `ggml-org/llama.cpp`.
    pub(crate) release_repo: &'static str,
    /// The installed release.
    pub(crate) installed_tag: Option<String>,
    /// When it was installed, UTC.
    pub(crate) installed_at: Option<String>,
    /// The installed build's backend.
    pub(crate) backend: Option<String>,
    /// The latest release.
    pub(crate) latest_tag: Option<String>,
    /// Whether the latest release is newer than the installed one.
    pub(crate) update_available: bool,
    /// Whether an update is available and the install is at least 3 days
    /// old.
    pub(crate) stale: bool,
    /// Whole days since the install (UTC dates).
    pub(crate) age_days: Option<i64>,
    /// The download size of the latest release's build for the installed
    /// backend, NVIDIA's libraries included.
    pub(crate) update_size_bytes: Option<u64>,
    /// Why the latest release could not be looked up.
    pub(crate) error: Option<String>,
    /// The llama.cpp job (S-13.26).
    pub(crate) job: View,
}

/// How many days old an install must be to count as stale.
pub(crate) const STALE_DAYS: i64 = 3;

/// The build number of `tag`: the digits after a leading `b`.
fn number(tag: &str) -> Option<u64> {
    let digits: String = tag
        .strip_prefix('b')?
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// Whether `latest` is an update over `installed` (S-13.24): never when
/// either is empty or both are the same; by build number when both have
/// one (never a downgrade), and with the same number only when `latest`
/// is not the plain `b<number>`; always when either has none.
pub(crate) fn update_available(installed: &str, latest: &str) -> bool {
    if installed.is_empty() || latest.is_empty() || installed == latest {
        return false;
    }
    match (number(installed), number(latest)) {
        (Some(old), Some(new)) if old != new => new > old,
        (Some(_), Some(_)) => !is_build_tag(latest),
        _ => true,
    }
}

/// The days from the date of `installed_at` (`YYYY-MM-DDTHH:MM:SSZ`) to
/// `today`, both UTC; `None` when it cannot be read.
pub(crate) fn age_days(installed_at: &str, today: time::Date) -> Option<i64> {
    let part = |range: std::ops::Range<usize>| installed_at.get(range)?.parse::<u16>().ok();
    let year = i32::from(part(0..4)?);
    let month = time::Month::try_from(u8::try_from(part(5..7)?).ok()?).ok()?;
    let day = u8::try_from(part(8..10)?).ok()?;
    let date = time::Date::from_calendar_date(year, month, day).ok()?;
    Some((today - date).whole_days())
}

/// Whether an install `age_days` old is stale: an update is available
/// and it is at least [`STALE_DAYS`] old.
pub(crate) fn stale(update_available: bool, age_days: Option<i64>) -> bool {
    update_available && age_days.is_some_and(|days| days >= STALE_DAYS)
}

#[cfg(test)]
#[path = "update_check-tests.rs"]
mod tests;
