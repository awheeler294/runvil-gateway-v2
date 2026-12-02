//! The progress summary (C-7.4): whether the Gateway is busy, and a line of
//! text saying with what. `GET /admin/status` shows it as `progress` (C-7.2)
//! and `GET /admin/progress` streams it.
//!
//! The stream sends the summary at once, then one event each time it
//! changes, and a `: heartbeat` comment after each quiet spell of
//! [`HEARTBEAT`]. It never ends by itself: only when the Gateway stops. A
//! reader slower than the changes gets the newest summary, so its last event
//! always matches the Gateway's state.

mod routes;
mod status;

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use futures_util::Stream;
use schemars::JsonSchema;
use serde::Serialize;
use tokio::sync::watch;

use crate::startup::stop::Stop;

/// The quiet spell after which the stream sends a heartbeat comment (C-7.4).
pub(crate) const HEARTBEAT: Duration = Duration::from_secs(15);

/// The comment block that keeps a quiet stream open (C-7.4).
const HEARTBEAT_BLOCK: &str = ": heartbeat\n\n";

/// The summary: exactly the contract's two fields (C-7.4).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "ProgressSummary")]
pub(crate) struct Summary {
    /// Whether something is running.
    pub(crate) busy: bool,
    /// What, in words for people; never a key or a path.
    pub(crate) text: String,
}

impl Summary {
    /// The summary as one event block: `data: <json>` and a blank line.
    fn event(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_default();
        format!("data: {json}\n\n")
    }
}

/// The Gateway's one progress summary; clones share it.
#[derive(Debug, Clone)]
pub(crate) struct Progress(Arc<watch::Sender<Summary>>);

impl Default for Progress {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a summary's text is `<verb><name>`, or that and a percent
/// (`<verb><name> 42%`), so a task clears only its own text, never
/// another's, even one whose name starts with this one's.
pub(crate) fn own_text<'a>(verb: &'a str, name: &'a str) -> impl Fn(&Summary) -> bool + 'a {
    move |summary| {
        summary
            .text
            .strip_prefix(verb)
            .and_then(|rest| rest.strip_prefix(name))
            .is_some_and(|tail| {
                tail.is_empty()
                    || tail
                        .strip_prefix(' ')
                        .and_then(|percent| percent.strip_suffix('%'))
                        .is_some_and(|digits| {
                            !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
                        })
            })
    }
}

impl Progress {
    /// Idle: not busy, no text.
    pub(crate) fn new() -> Self {
        Self(Arc::new(watch::Sender::new(Summary::default())))
    }

    /// The summary now.
    pub(crate) fn snapshot(&self) -> Summary {
        self.0.borrow().clone()
    }

    /// A receiver of the summary, for a reader off the runtime (the tray's
    /// status line, C-3.9).
    pub(crate) fn watch(&self) -> watch::Receiver<Summary> {
        self.0.subscribe()
    }

    /// Replaces the summary; readers hear of it only when it differs.
    pub(crate) fn set(&self, summary: Summary) {
        self.0.send_if_modified(|current| {
            if *current == summary {
                false
            } else {
                *current = summary;
                true
            }
        });
    }

    /// Clears the summary only while `own` says it is the caller's own,
    /// so another task's text stays (OVERNIGHT-DECISIONS.md 195).
    pub(crate) fn clear_if(&self, own: impl Fn(&Summary) -> bool) {
        self.0.send_if_modified(|current| {
            if own(current) && *current != Summary::default() {
                *current = Summary::default();
                true
            } else {
                false
            }
        });
    }

    /// The event stream of `GET /admin/progress`: the summary now, then
    /// each change, with a heartbeat after every quiet `heartbeat`, until
    /// `stop` is asked for.
    pub(crate) fn events(
        &self,
        stop: &Stop,
        heartbeat: Duration,
    ) -> impl Stream<Item = Result<String, Infallible>> + Send + 'static {
        let state = Events {
            summary: self.0.subscribe(),
            stopping: stop.watch(),
            heartbeat,
            first: true,
        };
        futures_util::stream::unfold(state, |mut state| async move {
            let block = state.next().await?;
            Some((Ok(block), state))
        })
    }
}

/// Where one reader's stream is.
struct Events {
    summary: watch::Receiver<Summary>,
    stopping: watch::Receiver<bool>,
    heartbeat: Duration,
    first: bool,
}

impl Events {
    /// The next block to send, or `None` when the stream ends.
    async fn next(&mut self) -> Option<String> {
        if self.first {
            self.first = false;
            return Some(self.summary.borrow_and_update().event());
        }
        tokio::select! {
            biased;
            _ = self.stopping.wait_for(|stopping| *stopping) => None,
            changed = self.summary.changed() => match changed {
                Ok(()) => Some(self.summary.borrow_and_update().event()),
                Err(_) => None,
            },
            () = tokio::time::sleep(self.heartbeat) => Some(HEARTBEAT_BLOCK.to_owned()),
        }
    }
}

#[cfg(test)]
#[path = "progress-tests.rs"]
mod tests;
