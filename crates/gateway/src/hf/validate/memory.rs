//! What the token check remembers, and its limits (S-17.10), held in
//! memory only and lost when the Gateway stops: never written to disk and
//! never logged, the tokens' hashes included.
//!
//! - [`Kept`]: answers by the SHA-256 of the token and the Hugging Face
//!   address (the token itself is not kept): `valid` and `invalid` for an
//!   hour, the others for 15 seconds, or for Hugging Face's `Retry-After`
//!   when that is longer; at most 4,096, expired ones dropped first, and
//!   when it is still full the new one is not kept. A kept `rate_limited`
//!   gives the seconds still to wait, at least 1, never the first figure.
//! - [`Callers`]: at most 3 checks that reach Hugging Face per caller
//!   address in any hour, for at most 4,096 addresses (after old ones are
//!   dropped); past that, how long to wait. The route is for this computer
//!   only, so every loopback address (`127.0.0.0/8`, `::1`, and IPv4
//!   loopback written as IPv6) is one caller. A check that got no answer
//!   from Hugging Face is given back.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

use super::{Checked, Status};

/// How long `valid` and `invalid` are kept, and the window of the caller
/// limit.
pub(super) const HOUR: Duration = Duration::from_secs(3600);

/// How long the other answers are kept, unless `Retry-After` is longer.
pub(super) const SHORT: Duration = Duration::from_secs(15);

/// The most answers kept.
pub(super) const MAX_KEPT: usize = 4096;

/// The most checks that reach Hugging Face per caller address in an hour.
pub(super) const CHECKS_PER_HOUR: usize = 3;

/// The most caller addresses tracked.
pub(super) const MAX_CALLERS: usize = 4096;

/// What an answer is kept by: the SHA-256 of the token and the Hugging Face
/// address.
pub(super) type Key = ([u8; 32], String);

/// An answer kept: until when, and until when Hugging Face asked to wait.
#[derive(Clone, Copy)]
struct Entry {
    answer: Checked,
    until: Instant,
    wait_until: Option<Instant>,
}

/// Answers kept, each until it expires.
#[derive(Default)]
pub(super) struct Kept {
    answers: HashMap<Key, Entry>,
}

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kept")
            .field("answers", &self.answers.len())
            .finish()
    }
}

impl Kept {
    /// The answer kept for `key` at `now`, if it has not expired.
    pub(super) fn get(&self, key: &Key, now: Instant) -> Option<Checked> {
        let entry = self.answers.get(key).filter(|entry| now < entry.until)?;
        let mut answer = entry.answer;
        if let Some(wait_until) = entry.wait_until {
            let left = wait_until.saturating_duration_since(now);
            let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
            answer.retry_after_seconds = Some(seconds.max(1));
        }
        Some(answer)
    }

    /// Keeps `answer` for `key` from `now` for `kept_for`: expired answers
    /// are dropped first when full, and when it is still full it is not
    /// kept.
    pub(super) fn keep(&mut self, key: Key, answer: Checked, kept_for: Duration, now: Instant) {
        // A time past what the clock can hold is not kept.
        let Some(until) = now.checked_add(kept_for) else {
            return;
        };
        if self.answers.len() >= MAX_KEPT && !self.answers.contains_key(&key) {
            self.answers.retain(|_, entry| now < entry.until);
            if self.answers.len() >= MAX_KEPT {
                return;
            }
        }
        let wait_until = answer
            .retry_after_seconds
            .and_then(|seconds| now.checked_add(Duration::from_secs(seconds)));
        self.answers.insert(
            key,
            Entry {
                answer,
                until,
                wait_until,
            },
        );
    }
}

/// How long `answer` is kept, given Hugging Face's `Retry-After` in
/// seconds (S-17.10).
pub(super) fn kept_for(answer: &Checked, retry_after: Option<u64>) -> Duration {
    match answer.status {
        Status::Valid | Status::Invalid => HOUR,
        _ => retry_after.map_or(SHORT, |seconds| SHORT.max(Duration::from_secs(seconds))),
    }
}

/// The checks each caller address made in the last hour.
#[derive(Default)]
pub(super) struct Callers {
    seen: HashMap<IpAddr, VecDeque<Instant>>,
}

impl fmt::Debug for Callers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Callers")
            .field("addresses", &self.seen.len())
            .finish()
    }
}

impl Callers {
    /// Uses one of `caller`'s checks at `now`; else the seconds it must
    /// wait: until the oldest of its three is an hour old, plus 1, or 3600
    /// when no more addresses can be tracked.
    pub(super) fn take(&mut self, caller: IpAddr, now: Instant) -> Result<(), u64> {
        let caller = one_for_loopback(caller);
        if !self.seen.contains_key(&caller) && self.seen.len() >= MAX_CALLERS {
            self.seen.retain(|_, checks| {
                drop_old(checks, now);
                !checks.is_empty()
            });
            if self.seen.len() >= MAX_CALLERS {
                return Err(HOUR.as_secs());
            }
        }
        let checks = self.seen.entry(caller).or_default();
        drop_old(checks, now);
        if checks.len() >= CHECKS_PER_HOUR {
            let oldest = checks.front().copied().unwrap_or(now);
            let left = HOUR.saturating_sub(now.saturating_duration_since(oldest));
            return Err(left.as_secs() + 1);
        }
        checks.push_back(now);
        Ok(())
    }

    /// Gives back the check `caller` took at `made`: it never reached
    /// Hugging Face.
    pub(super) fn give_back(&mut self, caller: IpAddr, made: Instant) {
        let caller = one_for_loopback(caller);
        if let Some(checks) = self.seen.get_mut(&caller)
            && let Some(place) = checks.iter().position(|taken| *taken == made)
        {
            checks.remove(place);
        }
    }
}

/// `caller`, with every loopback address counted as `127.0.0.1`.
fn one_for_loopback(caller: IpAddr) -> IpAddr {
    let caller = caller.to_canonical();
    if caller.is_loopback() {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        caller
    }
}

/// Drops the checks in `checks` (oldest first) that are an hour old at
/// `now`.
fn drop_old(checks: &mut VecDeque<Instant>, now: Instant) {
    while checks
        .front()
        .is_some_and(|made| now.saturating_duration_since(*made) >= HOUR)
    {
        checks.pop_front();
    }
}

#[cfg(test)]
#[path = "memory-tests.rs"]
mod tests;
