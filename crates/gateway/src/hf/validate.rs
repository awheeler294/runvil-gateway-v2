//! Checking a Hugging Face token (S-17.9, S-17.10): `POST
//! /admin/hf/token/validate`, signed up in [`routes`].
//!
//! The token is the request's (S-17.5): the caller's `X-Runvil-HF-Token`;
//! else, for the owner's page, the Gateway's own; else none, which answers
//! `missing` without asking anything. Otherwise the Gateway sends `GET
//! <[hf] base_url>/api/whoami-v2` with `Authorization: Bearer <token>`,
//! following redirects as S-17.4 says (the token never goes past Hugging
//! Face's own address), and reads only the status: 2xx `valid`, 401
//! `invalid`, 429 `rate_limited` (with `Retry-After` read as whole seconds,
//! at least 1; anything else in it counts as none), anything else, no
//! answer within 10 seconds or no connection `unavailable`.
//!
//! What it remembers and its limits are in [`memory`], in memory only: a
//! kept answer is given first; then a check under way for the same token
//! and address is waited for (at most 30 seconds, then `unavailable`);
//! only then is one of the caller's three checks an hour used, and given
//! back when Hugging Face does not answer (no connection, or nothing
//! within the limit), since only checks that reach it count. The caller is
//! the peer's address, its port aside, with every loopback address one
//! caller. The token is never kept, shown or logged (S-3.15).

mod memory;
mod routes;

use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use reqwest::Client;
use reqwest::header::{HeaderMap, RETRY_AFTER};
use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use tokio::sync::watch;

use crate::download::hub::Hub;
use memory::{Callers, Kept, Key, kept_for};

/// How long the call to Hugging Face may take in all (S-17.9).
pub(crate) const LIMIT: Duration = Duration::from_secs(10);

/// How long a request waits for a check of the same token under way
/// (S-17.10).
pub(crate) const WAIT: Duration = Duration::from_secs(30);

/// What the check says (S-17.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "HfTokenCheckStatus")]
pub(crate) enum Status {
    /// No token to check.
    Missing,
    /// Hugging Face accepts it.
    Valid,
    /// Hugging Face refuses it (401).
    Invalid,
    /// Hugging Face answered 429, or this caller has used up its checks.
    RateLimited,
    /// Any other answer, no answer within 10 seconds, or no connection.
    Unavailable,
}

/// `POST /admin/hf/token/validate`'s answer (S-17.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "HfTokenCheck")]
pub(crate) struct Checked {
    /// What the check says.
    pub(crate) status: Status,
    /// With `rate_limited` only: the seconds to wait before checking again
    /// (at least 1), or null when not known.
    pub(crate) retry_after_seconds: Option<u64>,
}

impl Checked {
    /// An answer without a wait.
    const fn plain(status: Status) -> Self {
        Self {
            status,
            retry_after_seconds: None,
        }
    }
}

/// The checks' state: answers kept, the callers' checks, and the checks
/// under way by token and address.
#[derive(Default)]
struct State {
    kept: Kept,
    callers: Callers,
    running: HashMap<Key, watch::Receiver<Option<Checked>>>,
}

/// The token check's memory and limits, one per Gateway (S-17.10). Its
/// `Debug` shows no token and no hash.
pub(crate) struct Checks {
    state: Arc<Mutex<State>>,
    /// How long the call to Hugging Face may take.
    limit: Duration,
    /// How long a request waits for a check under way.
    wait: Duration,
    /// The time now.
    clock: Clock,
}

/// Where the checks read the time now.
pub(crate) type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;

impl fmt::Debug for Checks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Checks")
            .field("limit", &self.limit)
            .field("wait", &self.wait)
            .finish_non_exhaustive()
    }
}

impl Default for Checks {
    fn default() -> Self {
        Self::with_limits(LIMIT, WAIT)
    }
}

/// `mutex`'s value, also after a panic elsewhere.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Checks {
    /// Checks with these limits instead of the spec's.
    pub(crate) fn with_limits(limit: Duration, wait: Duration) -> Self {
        Self {
            state: Arc::new(Mutex::new(State::default())),
            limit,
            wait,
            clock: Arc::new(Instant::now),
        }
    }

    /// The same, reading the time from `clock`.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    /// What Hugging Face at `base` says of `token` for `caller`, through
    /// `client`.
    pub(crate) async fn check(
        &self,
        client: &Client,
        base: &str,
        token: Option<String>,
        caller: IpAddr,
    ) -> Checked {
        let Some(token) = token else {
            return Checked::plain(Status::Missing);
        };
        let key = key_of(&token, base);
        let mut answer = {
            let mut state = locked(&self.state);
            let now = (self.clock)();
            if let Some(kept) = state.kept.get(&key, now) {
                return kept;
            }
            if let Some(running) = state.running.get(&key) {
                running.clone()
            } else {
                if let Err(seconds) = state.callers.take(caller, now) {
                    return Checked {
                        status: Status::RateLimited,
                        retry_after_seconds: Some(seconds),
                    };
                }
                let (send, receive) = watch::channel(None);
                state.running.insert(key.clone(), receive.clone());
                let hub = Hub::with_client(client.clone(), base, Some(&token));
                let under_way = UnderWay {
                    state: Arc::clone(&self.state),
                    key,
                    caller,
                    made: now,
                    clock: Arc::clone(&self.clock),
                };
                let limit = self.limit;
                // On its own, so a caller that stops waiting leaves it to
                // answer the others.
                tokio::spawn(async move {
                    let asked = ask(&hub, limit).await;
                    let answer = asked.answer;
                    under_way.done(&asked);
                    // Nobody may be waiting any more.
                    let _ = send.send(Some(answer));
                });
                receive
            }
        };
        match tokio::time::timeout(self.wait, answer.wait_for(Option::is_some)).await {
            Ok(Ok(found)) => found.unwrap_or(Checked::plain(Status::Unavailable)),
            Ok(Err(_)) | Err(_) => Checked::plain(Status::Unavailable),
        }
    }
}

/// A check under way: when it ends, even by a panic, it is no longer
/// running; with an answer, the answer is kept.
struct UnderWay {
    state: Arc<Mutex<State>>,
    key: Key,
    /// Who asked, and when their check was taken.
    caller: IpAddr,
    made: Instant,
    clock: Clock,
}

impl UnderWay {
    /// Keeps what was `asked`; a check Hugging Face never answered is
    /// given back to its caller.
    fn done(&self, asked: &Asked) {
        let now = (self.clock)();
        let mut state = locked(&self.state);
        if !asked.reached {
            state.callers.give_back(self.caller, self.made);
        }
        let kept_for = kept_for(&asked.answer, asked.retry_after);
        state
            .kept
            .keep(self.key.clone(), asked.answer, kept_for, now);
    }
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        locked(&self.state).running.remove(&self.key);
    }
}

/// The key an answer for `token` at `base` is kept by: the token's SHA-256,
/// never the token.
fn key_of(token: &str, base: &str) -> Key {
    (Sha256::digest(token.as_bytes()).into(), base.to_owned())
}

/// Hugging Face's `Retry-After` in `headers`, read as whole seconds, at
/// least 1; none when missing or not a number.
fn retry_after(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .map(|seconds| seconds.max(1))
}

/// What asking Hugging Face gave.
struct Asked {
    answer: Checked,
    /// Its `Retry-After`, in seconds.
    retry_after: Option<u64>,
    /// Whether Hugging Face answered at all.
    reached: bool,
}

impl Asked {
    /// No answer from Hugging Face.
    const NONE: Self = Self {
        answer: Checked::plain(Status::Unavailable),
        retry_after: None,
        reached: false,
    };
}

/// Asks Hugging Face through `hub` within `limit`.
async fn ask(hub: &Hub, limit: Duration) -> Asked {
    let url = format!("{}/api/whoami-v2", hub.base());
    let response = match tokio::time::timeout(limit, hub.get(&url, None)).await {
        Ok(Ok(response)) => response,
        Ok(Err(reason)) => {
            tracing::warn!("checking a Hugging Face token: no answer ({reason})");
            return Asked::NONE;
        }
        Err(_) => {
            tracing::warn!(
                "checking a Hugging Face token: no answer within {} seconds",
                limit.as_secs()
            );
            return Asked::NONE;
        }
    };
    let code = response.status().as_u16();
    let retry = retry_after(response.headers());
    let answer = match code {
        200..=299 => Checked::plain(Status::Valid),
        401 => Checked::plain(Status::Invalid),
        429 => Checked {
            status: Status::RateLimited,
            retry_after_seconds: retry,
        },
        _ => Checked::plain(Status::Unavailable),
    };
    tracing::info!(
        "checked a Hugging Face token: Hugging Face answered {code} ({:?})",
        answer.status
    );
    Asked {
        answer,
        retry_after: retry,
        reached: true,
    }
}

#[cfg(test)]
#[path = "validate-tests.rs"]
mod tests;
