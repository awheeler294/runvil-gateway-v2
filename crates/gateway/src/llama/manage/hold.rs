//! GitHub's rate limit (S-13.9): a 403 or 429 answer that is a rate limit
//! (a 429, a `Retry-After` header, `X-RateLimit-Remaining: 0`, or a 403
//! whose body's first 2048 bytes say `rate limit` or `abuse detection`)
//! starts a hold of `Retry-After` seconds, else `X-RateLimit-Reset` less
//! now, else 15 minutes (also when the header's number cannot be read),
//! kept between 0 and 1 hour and never shortened. Every rate-limit answer
//! starts it, the installs' own lookups' included (OVERNIGHT-DECISIONS.md
//! 187). While it lasts, the update check, the build list, the switch's
//! release lookup and the release notes do not call GitHub (the installs'
//! own lookups do not check it).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use reqwest::header::HeaderMap;

/// The longest hold.
pub(crate) const LONGEST: Duration = Duration::from_hours(1);

/// The hold when no header says how long.
pub(crate) const DEFAULT: Duration = Duration::from_mins(15);

/// How much of a 403's body is read for the words.
pub(crate) const BODY_START: usize = 2048;

/// The hold; clones share it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Hold(Arc<Mutex<Option<Instant>>>);

impl Hold {
    /// Starts a hold of `length` from now.
    pub(crate) fn start(&self, length: Duration) {
        self.start_at(Instant::now(), length);
    }

    /// Starts a hold of `length` (at most [`LONGEST`]) from `now`; a hold
    /// already lasting longer is kept.
    pub(crate) fn start_at(&self, now: Instant, length: Duration) {
        let until = now + length.min(LONGEST);
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if held.is_none_or(|before| before < until) {
            *held = Some(until);
        }
    }

    /// How long the hold still lasts, if one does.
    pub(crate) fn remaining(&self) -> Option<Duration> {
        self.remaining_at(Instant::now())
    }

    /// How long the hold lasts after `now`, if it does.
    pub(crate) fn remaining_at(&self, now: Instant) -> Option<Duration> {
        let held = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        held.and_then(|until| until.checked_duration_since(now))
            .filter(|left| !left.is_zero())
    }
}

/// The lookup's error during a hold that lasts `left` more.
pub(crate) fn text(left: Duration) -> String {
    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    format!("GitHub is rate limiting the Gateway's requests; asking again in {seconds} s")
}

/// The hold a GitHub answer `status` with `headers` and the start of its
/// body starts, when it is a rate limit; `now` is the Unix time in seconds.
pub(crate) fn rate_limit(
    status: u16,
    headers: &HeaderMap,
    body_start: &[u8],
    now: u64,
) -> Option<Duration> {
    if !matches!(status, 403 | 429) {
        return None;
    }
    let header = |name: &str| {
        headers
            .get(name)
            .map(|value| value.to_str().unwrap_or_default().trim().to_owned())
    };
    let retry_after = header("retry-after");
    let remaining_zero = header("x-ratelimit-remaining").as_deref() == Some("0");
    let words = || {
        let start = &body_start[..body_start.len().min(BODY_START)];
        let start = String::from_utf8_lossy(start).to_lowercase();
        start.contains("rate limit") || start.contains("abuse detection")
    };
    if !(status == 429 || retry_after.is_some() || remaining_zero || words()) {
        return None;
    }
    let length = if let Some(retry_after) = retry_after {
        retry_after
            .parse::<u64>()
            .map_or(DEFAULT, Duration::from_secs)
    } else if let Some(reset) = header("x-ratelimit-reset") {
        reset.parse::<u64>().map_or(DEFAULT, |reset| {
            Duration::from_secs(reset.saturating_sub(now))
        })
    } else {
        DEFAULT
    };
    Some(length.min(LONGEST))
}

#[cfg(test)]
#[path = "hold-tests.rs"]
mod tests;
