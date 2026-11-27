//! A token Hugging Face refuses: reading again without it (S-17.6), for
//! the reads of a load of `org/repo:QUANT`, a download from the download
//! routes, a version list and a question about a repo not on the computer
//! (S-9.18), each with a record of its own, forgotten when
//! it ends. The relay, the token check, the search and model routes and a
//! pinned link's file never go through here: their reads are sent once.
//!
//! A read sent with the token whose answer is 401 (from a request that
//! carried the token) is sent again at once without `Authorization`, with
//! the same method, range and limits (its own 15 seconds to connect and 60
//! for each read, as every read; nothing is shared across the two). Below
//! 400 it is used and the record notes "read without the token", with
//! S-17.6's warning; a 404 `EntryNotFound` the same, without the warning.
//! Anything else: the first 401 is used, the record notes "failed too",
//! and S-17.6's info line names the kind. Once "read without the token": in
//! a load, a version list or a repo question later reads go without the
//! token first and only a 401 sends them again with it (a 401 then notes
//! "failed too"); in a download they never carry it again (nor after
//! "failed too": once refused, never again, S-18.14), and S-17.6's download
//! line is logged once. No read is sent more than twice, and the token never goes
//! anywhere it would not go anyway (S-17.4); the log names no token.

use std::sync::{Mutex, PoisonError};

use reqwest::{Response, StatusCode};

use super::{GetError, Hub, Redirects};

/// How later reads go once the record notes "read without the token".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Retry {
    /// A load, a version list or a repo question: without the token first,
    /// with it again only after a 401.
    Load,
    /// A download from the download routes: never with the token again.
    Download,
}

/// What the record notes (S-17.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Noted {
    /// Nothing refused yet.
    #[default]
    Nothing,
    /// "read without the token".
    ReadWithout,
    /// "refused, and the read without it failed too".
    FailedToo,
}

/// One load's, download's or version list's record.
#[derive(Debug)]
pub(super) struct Record {
    mode: Retry,
    noted: Mutex<Noted>,
}

impl Record {
    /// A record that notes nothing yet.
    pub(super) fn new(mode: Retry) -> Self {
        Self {
            mode,
            noted: Mutex::new(Noted::Nothing),
        }
    }

    /// What it notes.
    pub(super) fn get(&self) -> Noted {
        *self.noted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes `noted`.
    fn set(&self, noted: Noted) {
        *self.noted.lock().unwrap_or_else(PoisonError::into_inner) = noted;
    }

    /// Notes "read without the token", with S-17.6's warning when `warn`;
    /// a download logs once that it goes on without the token.
    fn read_without(&self, warn: bool) {
        if warn {
            tracing::warn!(
                "Hugging Face refused the credential (401); read anonymously instead. Update or clear the Hugging Face token."
            );
        }
        if self.mode == Retry::Download && self.get() != Noted::ReadWithout {
            tracing::warn!(
                "Hugging Face rejected the saved token (HTTP 401); downloading without it. Update or remove the token in Settings if it has expired or been revoked."
            );
        }
        self.set(Noted::ReadWithout);
    }

    /// Notes "failed too": the read without the token ended as `kind`.
    fn failed_too(&self, kind: &str) {
        tracing::info!(
            "Hugging Face refused the credential (401); the anonymous retry failed too: {kind}"
        );
        self.set(Noted::FailedToo);
    }
}

/// Whether `response` is Hugging Face's 404 for a file that is not there.
fn entry_not_found(response: &Response) -> bool {
    response.status() == StatusCode::NOT_FOUND
        && response
            .headers()
            .get("x-error-code")
            .is_some_and(|code| code.as_bytes() == b"EntryNotFound")
}

/// `GET url` through `hub`, which has a token, with `record`'s rule.
pub(super) async fn get(
    hub: &Hub,
    record: &Record,
    url: &str,
    from: Option<u64>,
    rule: Redirects,
) -> Result<Response, GetError> {
    let send = |with_token: bool| hub.send(url, from, rule, with_token);
    match (record.mode, record.get()) {
        // Once refused, a download never sends the token again (S-18.14).
        (Retry::Download, Noted::ReadWithout | Noted::FailedToo) => send(false)
            .await
            .map(|(answer, _)| answer)
            .map_err(|(error, _)| error),
        (Retry::Load, Noted::ReadWithout) => {
            let (without, _) = send(false).await.map_err(|(error, _)| error)?;
            if without.status() != StatusCode::UNAUTHORIZED {
                return Ok(without);
            }
            drop(without);
            let (again, carried) = send(true).await.map_err(|(error, _)| error)?;
            if carried && again.status() == StatusCode::UNAUTHORIZED {
                record.set(Noted::FailedToo);
            }
            Ok(again)
        }
        (_, Noted::Nothing) | (Retry::Load, Noted::FailedToo) => {
            let (first, carried) = send(true).await.map_err(|(error, _)| error)?;
            if !carried || first.status() != StatusCode::UNAUTHORIZED {
                return Ok(first);
            }
            match send(false).await {
                Ok((again, _)) if again.status().as_u16() < 400 => {
                    record.read_without(true);
                    Ok(again)
                }
                Ok((again, _)) if entry_not_found(&again) => {
                    record.read_without(false);
                    Ok(again)
                }
                Ok((again, _)) => {
                    record.failed_too(&format!("HTTP {}", again.status().as_u16()));
                    Ok(first)
                }
                Err((_, kind)) => {
                    record.failed_too(kind);
                    Ok(first)
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "refused-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "refused-logs-tests.rs"]
mod logs_tests;
