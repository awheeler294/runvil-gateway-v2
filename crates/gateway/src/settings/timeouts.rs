//! `[timeouts]` (S-2.22): the load limits (S-1.11), the keep-alive interval
//! (S-8.1) and the reply limits (S-8.5, S-8.6), each defaulted and checked
//! (S-2.4).

use serde::Deserialize;

use super::problem::{Place, Problems};

/// `[timeouts] load_stall_seconds` when left out (S-2.22).
pub(crate) const DEFAULT_LOAD_STALL_SECONDS: u64 = 600;

/// `[timeouts] load_max_seconds` when left out (S-2.22).
pub(crate) const DEFAULT_LOAD_MAX_SECONDS: u64 = 3600;

/// `[timeouts] keepalive_seconds` when left out (S-2.22).
pub(crate) const DEFAULT_KEEPALIVE_SECONDS: u64 = 5;

/// `[timeouts] first_token_seconds` when left out (S-2.22): 20 minutes.
pub(crate) const DEFAULT_FIRST_TOKEN_SECONDS: u64 = 1200;

/// `[timeouts] stream_stall_seconds` when left out (S-2.22): 2 minutes.
pub(crate) const DEFAULT_STREAM_STALL_SECONDS: u64 = 120;

/// `[timeouts]` as written.
#[derive(Debug, Default, Deserialize)]
#[expect(
    clippy::struct_field_names,
    reason = "the fields are the settings file's key names (S-2.22)"
)]
pub(super) struct Timeouts {
    load_stall_seconds: Option<i64>,
    load_max_seconds: Option<i64>,
    keepalive_seconds: Option<i64>,
    first_token_seconds: Option<i64>,
    stream_stall_seconds: Option<i64>,
}

/// `[timeouts]` defaulted and checked, in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Checked {
    pub(super) load_stall: u64,
    pub(super) load_max: u64,
    pub(super) keepalive: u64,
    /// 0 = no limit.
    pub(super) first_token: u64,
    pub(super) stream_stall: u64,
}

impl Timeouts {
    /// Every value, defaulted and checked; each problem is added to
    /// `problems` (S-2.4).
    pub(super) fn checked(&self, problems: &mut Problems) -> Checked {
        let mut get = |key, value, default| at_least_one(key, value, default, problems);
        let load_stall = get(
            "load_stall_seconds",
            self.load_stall_seconds,
            DEFAULT_LOAD_STALL_SECONDS,
        );
        let load_max = get(
            "load_max_seconds",
            self.load_max_seconds,
            DEFAULT_LOAD_MAX_SECONDS,
        );
        let keepalive = get(
            "keepalive_seconds",
            self.keepalive_seconds,
            DEFAULT_KEEPALIVE_SECONDS,
        );
        let stream_stall = get(
            "stream_stall_seconds",
            self.stream_stall_seconds,
            DEFAULT_STREAM_STALL_SECONDS,
        );
        let first_token = match self.first_token_seconds.map(u64::try_from) {
            None => DEFAULT_FIRST_TOKEN_SECONDS,
            Some(Ok(value)) => value,
            Some(Err(_)) => {
                problems.at(
                    Place::key(&["timeouts", "first_token_seconds"]),
                    "timeouts.first_token_seconds: expected a whole number, 0 or more",
                );
                DEFAULT_FIRST_TOKEN_SECONDS
            }
        };
        Checked {
            load_stall,
            load_max,
            keepalive,
            first_token,
            stream_stall,
        }
    }
}

/// `[timeouts] <key>`: `value`, or `default` when left out; a value below 1
/// is a problem (S-2.4) and gives `default`.
fn at_least_one(key: &str, value: Option<i64>, default: u64, problems: &mut Problems) -> u64 {
    match value.map(u64::try_from) {
        None => default,
        Some(Ok(value)) if value >= 1 => value,
        Some(_) => {
            problems.at(
                Place::key(&["timeouts", key]),
                format!("timeouts.{key} must be at least 1"),
            );
            default
        }
    }
}
