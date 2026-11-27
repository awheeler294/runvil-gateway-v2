//! The request monitor (S-21.14 to S-21.24): while `[server]
//! request_monitor` is on (a change takes effect from the next request,
//! S-2.21), every chat whose body is a JSON object is recorded as a row
//! from its arrival until its reply has been sent, refused ones with their
//! error. The record is kept in memory only: nothing is written to disk or
//! to the log, and a restart empties it.
//!
//! Recording never changes or delays a request or its reply: the prompt
//! text is built once from the parsed body ([`prompt`]), the reply is read
//! as its pieces pass ([`watch`], [`reply`]), within fixed caps, and
//! nothing that goes wrong in recording reaches the caller. Keys are hidden
//! when a row is read ([`row`], decision 579). [`keep`] says what is kept;
//! [`routes`] reads and clears it (S-21.21 to S-21.23).

mod keep;
pub(crate) mod prompt;
pub(crate) mod reply;
mod routes;
pub(crate) mod row;
mod watch;

use std::fmt::{self, Write as _};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use serde_json::{Map, Value};

use super::Secrets;
use keep::{Budget, Limits, Rows, Shared, lock};
use row::{Entry, NAME, PREVIEW, Row, SLACK, Status, now_seconds};

pub(crate) use watch::Recording;

/// The request monitor; one per Gateway.
pub(crate) struct Monitor {
    /// `[server] request_monitor`.
    enabled: AtomicBool,
    /// The Gateway's key, the saved keys and the sign-in cookie, hidden
    /// by value when a row is read (decision 579).
    pub(crate) secrets: Secrets,
    rows: Mutex<Rows>,
    limits: Limits,
    /// What the recordings hold while gathering.
    budget: Budget,
}

impl fmt::Debug for Monitor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Monitor")
            .field("enabled", &self.enabled())
            .finish_non_exhaustive()
    }
}

impl Monitor {
    /// A monitor, recording when `enabled`, hiding `secrets` when read.
    pub(crate) fn new(enabled: bool, secrets: Secrets) -> Self {
        Self {
            enabled: AtomicBool::new(enabled),
            secrets,
            rows: Mutex::new(Rows::default()),
            limits: Limits::SPEC,
            budget: Budget::default(),
        }
    }

    /// This monitor keeping to `limits` instead of the spec's.
    #[cfg(test)]
    pub(crate) fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// The bytes the recordings hold now while gathering.
    #[cfg(test)]
    pub(crate) fn gathering(&self) -> usize {
        self.budget.used()
    }

    /// Whether new requests are recorded.
    pub(crate) fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// Records new requests from now on when `on` (S-2.21).
    pub(crate) fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    /// Starts a row for the request `body` sent to `route`, arrived at
    /// `arrived`, with the key or cookie when `with_key`; `None` while
    /// the monitor is off.
    pub(crate) fn start(
        self: &Arc<Self>,
        route: &str,
        body: &Map<String, Value>,
        with_key: bool,
        arrived: Instant,
    ) -> Option<Recording> {
        if !self.enabled() {
            return None;
        }
        let text = prompt::text(route, body);
        let head: String = text.chars().take(PREVIEW + SLACK).collect();
        let now = now_seconds();
        let row = Row {
            id: new_id(),
            route: route.to_owned(),
            model: body
                .get("model")
                .and_then(Value::as_str)
                .map(|model| row::keep(model, NAME + SLACK)),
            with_key,
            local: None,
            status: Status::Running,
            started_at: now,
            updated_at: now,
            finished_at: None,
            arrived,
            ended: None,
            prompt_whole: head.len() == text.len(),
            prompt_head: head,
            prompt: Some(Arc::new(text)),
            gathered: reply::Gathered::default(),
            first_token_ms: None,
            error: None,
        };
        let row: Shared = Arc::new(Mutex::new(row));
        let mut rows = self.rows();
        rows.running.push(Arc::clone(&row));
        rows.trim(self.limits);
        drop(rows);
        Some(Recording::new(Arc::clone(self), row))
    }

    /// Ends `row` with `status` and the error message `error`, unless it
    /// has ended already; it then counts among the finished rows.
    fn finish(&self, row: &Shared, status: Status, error: Option<String>) {
        {
            let mut ended = lock(row);
            if ended.status != Status::Running {
                return;
            }
            let now = now_seconds();
            ended.status = status;
            ended.error = error.map(|message| row::keep(&message, row::ERROR + SLACK));
            ended.finished_at = Some(now);
            ended.updated_at = now;
            ended.ended = Some(Instant::now());
        }
        let mut rows = self.rows();
        if let Some(at) = rows.running.iter().position(|one| Arc::ptr_eq(one, row)) {
            let finished = rows.running.remove(at);
            rows.finished.push_front(finished);
        }
        rows.trim(self.limits);
    }

    /// Every row as shown, newest first, with the local model each was
    /// sent to.
    pub(crate) fn entries(&self) -> Vec<(Entry, Option<String>)> {
        let secrets = self.secrets.values();
        let now = Instant::now();
        self.all()
            .iter()
            .map(|row| {
                let row = lock(row);
                (row.entry(&secrets, now), row.local.clone())
            })
            .collect()
    }

    /// The row `id` as shown, its reply, and its full prompt (keys not yet
    /// hidden) unless let go; `None` when the monitor does not hold it.
    pub(crate) fn one(&self, id: &str) -> Option<(Entry, String, Option<Arc<String>>)> {
        let secrets = self.secrets.values();
        let found = self.all().into_iter().find(|row| lock(row).id == id)?;
        let row = lock(&found);
        Some((
            row.entry(&secrets, Instant::now()),
            row.reply(&secrets),
            row.prompt.clone(),
        ))
    }

    /// Drops every finished row; running rows stay (S-21.23).
    pub(crate) fn clear(&self) {
        self.rows().finished.clear();
    }

    /// The rows, newest first, copied out so no row is read under the
    /// list's lock.
    fn all(&self) -> Vec<Shared> {
        self.rows().newest_first().cloned().collect()
    }

    fn rows(&self) -> std::sync::MutexGuard<'_, Rows> {
        self.rows.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A new row id: `mon-` and 32 lower-case hexadecimal digits, random, else
/// from the time and a count when the system gives no random bytes.
fn new_id() -> String {
    use rand::TryRng as _;
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let mut bytes = [0u8; 16];
    if rand::rngs::SysRng.try_fill_bytes(&mut bytes).is_err() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        bytes[..8].copy_from_slice(
            &u64::try_from(nanos % u128::from(u64::MAX))
                .unwrap_or(0)
                .to_le_bytes(),
        );
        bytes[8..].copy_from_slice(&COUNT.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    }
    let mut id = String::from("mon-");
    for byte in bytes {
        let _ = write!(id, "{byte:02x}");
    }
    id
}

#[cfg(test)]
#[path = "monitor-tests.rs"]
mod tests;
