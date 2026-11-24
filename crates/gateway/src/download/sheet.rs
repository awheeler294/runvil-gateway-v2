//! The Runvil cloud model sheet (C-14.1, S-16.29 to S-16.31).
//!
//! Once the Gateway serves ([`Sheets::start`], never delaying start-up),
//! the copy `<home>/.runvil/cloud-provider-models.json` is read; one that
//! parses with `schema_version` 1 is used at once. A download starts in the
//! background when the copy is missing, cannot be read or parsed, has
//! another version, or was generated more than 7 days ago. Only one
//! download runs at a time; a refresh that comes while one runs waits for
//! it ([`Sheets::download`]). A download is an anonymous `GET` of the
//! address in use (`RUNVIL_MODELS_SHEET_URL`, else `[server]
//! cloud_models_url`, else the contract's, E-1.23), with no key and no
//! identifying header, 10 seconds to connect, 30 seconds for each read and
//! 120 in all (decision 441); its body may be at most 4 MiB (an announced
//! larger length is refused before reading), must parse as the sheet and
//! have `schema_version` 1. Only then is it written over the copy (a
//! temporary file renamed, S-2.33) and used. A failed download keeps the
//! sheet in use, logs a warning and is remembered until one succeeds.

mod routes;
pub(crate) mod types;

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, Shared};
use reqwest::header::CONTENT_LENGTH;
use serde_json::Value;

use types::Sheet;

/// The contract's address of the sheet (C-14.1).
pub(crate) const DEFAULT_ADDRESS: &str = "https://github.com/cppalliance/runvil-cloud-providers/releases/download/models/cloud-provider-models.json";

/// The variable that decides the address when set (C-14.1, E-1.23).
pub(crate) const VARIABLE: &str = "RUNVIL_MODELS_SHEET_URL";

/// The copy's name, in `<home>/.runvil` (S-16.29).
pub(crate) const COPY: &str = "cloud-provider-models.json";

/// The largest body read, in bytes (S-16.29).
const BODY_LIMIT: usize = 4 * 1024 * 1024;

/// The most redirects a download follows (decision 441).
const MAX_REDIRECTS: usize = 10;

/// The age after which the copy is downloaded again (S-16.29).
const MAX_AGE: Duration = Duration::from_hours(7 * 24);

/// The sheet in use: as published, and read.
#[derive(Debug)]
pub(crate) struct InUse {
    /// Its bytes, as published (S-16.30).
    pub(crate) bytes: Vec<u8>,
    /// Its contents.
    pub(crate) sheet: Sheet,
}

/// Why a download failed: its code and message (S-16.31).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    /// `cloud_models_body_too_large`, `cloud_models_schema_version` or
    /// `cloud_models_unavailable`.
    pub(crate) code: &'static str,
    /// The message.
    pub(crate) message: String,
}

/// A download's outcome, shared by all who wait for it.
type Outcome = Result<Arc<InUse>, Failure>;

/// What the sheet's routes and start-up share.
#[derive(Debug, Default)]
struct State {
    /// Whether start-up has reached the sheet.
    started: bool,
    /// The sheet in use.
    in_use: Option<Arc<InUse>>,
    /// The last download's failure, until one succeeds.
    failed: Option<Failure>,
    /// The `[server] cloud_models_url` in effect.
    file_address: Option<String>,
}

/// The cloud model sheet; one per Gateway.
pub(crate) struct Sheets {
    client: reqwest::Client,
    copy: PathBuf,
    variable: Option<String>,
    state: Mutex<State>,
    running: Mutex<Option<Shared<BoxFuture<'static, Outcome>>>>,
}

impl fmt::Debug for Sheets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sheets")
            .field("copy", &self.copy)
            .finish_non_exhaustive()
    }
}

impl Sheets {
    /// The sheet kept in `state_dir`, its address `variable`'s when it
    /// decides ([`decided`]), else `file_address`, else the contract's.
    pub(crate) fn new(
        state_dir: &std::path::Path,
        variable: Option<std::ffi::OsString>,
        file_address: Option<String>,
    ) -> Result<Self, String> {
        let client = crate::llama::github::outside_client()
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .no_zstd()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .timeout(Duration::from_secs(120))
            .redirect(redirects())
            .build()
            .map_err(|error| format!("cannot make an HTTP client ({error})"))?;
        Ok(Self {
            client,
            copy: state_dir.join(COPY),
            variable: decided(variable),
            state: Mutex::new(State {
                file_address,
                ..State::default()
            }),
            running: Mutex::new(None),
        })
    }

    /// For the route tests' Gateway: a folder in the temporary folder that
    /// is never made, and an address on this computer nothing listens on
    /// (the discard port), so no test can reach GitHub or write into the
    /// crate's folder (decision 442).
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        let folder = std::env::temp_dir().join(format!("rgw-gate-sheet-{}", std::process::id()));
        let address = "http://127.0.0.1:9/cloud-provider-models.json";
        Self::new(&folder, Some(address.into()), None).unwrap_or_else(|why| panic!("{why}"))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The address a download uses now.
    pub(crate) fn address(&self) -> String {
        self.variable
            .clone()
            .or_else(|| self.state().file_address.clone())
            .unwrap_or_else(|| DEFAULT_ADDRESS.to_owned())
    }

    /// Uses `address` (`[server] cloud_models_url`) from the next download
    /// (an apply, E-1.23).
    pub(crate) fn set_file_address(&self, address: Option<String>) {
        self.state().file_address = address;
    }

    /// Start-up's part (S-16.29): reads the copy, and downloads in the
    /// background when it is missing, unreadable or old.
    pub(crate) fn start(self: &Arc<Self>) {
        let copy = std::fs::read(&self.copy)
            .ok()
            .and_then(|bytes| read(bytes).ok());
        let fresh = copy
            .as_ref()
            .is_some_and(|in_use| !is_old(&in_use.sheet.generated_at.0));
        {
            let mut state = self.state();
            state.started = true;
            state.in_use = copy.map(Arc::new);
        }
        if !fresh {
            let sheets = Arc::clone(self);
            tokio::spawn(async move { sheets.download().await });
        }
    }

    /// The sheet in use; else whether start-up has not reached it, and the
    /// last failure (S-16.30).
    pub(crate) fn in_use(&self) -> Result<Arc<InUse>, Option<Failure>> {
        let state = self.state();
        match &state.in_use {
            Some(in_use) => Ok(Arc::clone(in_use)),
            None => Err(state.failed.clone()),
        }
    }

    /// Whether start-up has reached the sheet (S-16.31's 503).
    pub(crate) fn started(&self) -> bool {
        self.state().started
    }

    /// Downloads the sheet now, or waits for the download already running
    /// (S-16.31).
    pub(crate) async fn download(self: &Arc<Self>) -> Outcome {
        let shared = {
            let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(shared) = running.as_ref() {
                shared.clone()
            } else {
                let sheets = Arc::clone(self);
                let task = tokio::spawn(async move {
                    let outcome = sheets.fetch().await;
                    sheets.finish(&outcome);
                    outcome
                });
                let shared = async move {
                    task.await.unwrap_or_else(|error| {
                        Err(Failure {
                            code: "cloud_models_unavailable",
                            message: format!("the cloud model sheet download stopped: {error}"),
                        })
                    })
                }
                .boxed()
                .shared();
                *running = Some(shared.clone());
                shared
            }
        };
        shared.await
    }

    /// Records `outcome`: the new sheet used, or the failure remembered and
    /// logged; the download is no longer running.
    fn finish(&self, outcome: &Outcome) {
        {
            let mut state = self.state();
            match outcome {
                Ok(in_use) => {
                    state.in_use = Some(Arc::clone(in_use));
                    state.failed = None;
                }
                Err(failure) => {
                    tracing::warn!("{}", failure.message);
                    state.failed = Some(failure.clone());
                }
            }
        }
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// One download, checked and written over the copy.
    async fn fetch(&self) -> Outcome {
        let address = self.address();
        let failed = |detail: String| Failure {
            code: "cloud_models_unavailable",
            message: format!("cloud model sheet download from {address} failed: {detail}"),
        };
        let reply = self
            .client
            .get(&address)
            .send()
            .await
            .map_err(|error| failed(crate::startup::causes(&error)))?;
        if !reply.status().is_success() {
            return Err(failed(format!("HTTP {}", reply.status().as_u16())));
        }
        let announced = reply
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok()?.parse::<u64>().ok());
        if let Some(length) = announced.filter(|length| *length > BODY_LIMIT as u64) {
            return Err(Failure {
                code: "cloud_models_body_too_large",
                message: format!(
                    "the cloud model sheet announced {length} bytes, more than the {BODY_LIMIT} allowed"
                ),
            });
        }
        let bytes = bounded(reply).await.map_err(&failed)?;
        let in_use = read(bytes).map_err(|refusal| match refusal {
            Refusal::Version(version) => Failure {
                code: "cloud_models_schema_version",
                message: format!(
                    "the cloud model sheet has schema version {version}; this Gateway reads version 1"
                ),
            },
            Refusal::Unreadable(detail) => failed(detail),
        })?;
        crate::settings::safe_write::replace(&self.copy, &in_use.bytes)
            .map_err(|error| failed(format!("cannot write {}: {error}", self.copy.display())))?;
        Ok(Arc::new(in_use))
    }
}

/// Why bytes are not a sheet this Gateway reads.
enum Refusal {
    /// Another schema version.
    Version(String),
    /// Not JSON of the sheet's shape, with why.
    Unreadable(String),
}

/// `bytes` as the sheet, when it parses with `schema_version` 1.
fn read(bytes: Vec<u8>) -> Result<InUse, Refusal> {
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|error| Refusal::Unreadable(format!("not JSON: {error}")))?;
    match value.get("schema_version") {
        Some(version) if version.as_u64() == Some(1) => {}
        Some(version) => return Err(Refusal::Version(version.to_string())),
        None => return Err(Refusal::Unreadable("no schema_version".to_owned())),
    }
    let sheet: Sheet = serde_json::from_value(value)
        .map_err(|error| Refusal::Unreadable(format!("not a cloud model sheet: {error}")))?;
    Ok(InUse { bytes, sheet })
}

/// At most [`BODY_LIMIT`] bytes of `reply`'s body; more is refused.
async fn bounded(mut reply: reqwest::Response) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    while let Some(chunk) = reply
        .chunk()
        .await
        .map_err(|error| crate::startup::causes(&error))?
    {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > BODY_LIMIT {
            return Err(format!("the body is over {BODY_LIMIT} bytes"));
        }
    }
    Ok(bytes)
}

/// The address `RUNVIL_MODELS_SHEET_URL`'s value `value` decides, the one
/// rule for when it counts as set (C-14.1, E-1.23): text that is not all
/// spaces, trimmed.
pub(crate) fn decided(value: Option<std::ffi::OsString>) -> Option<String> {
    let text = value?.into_string().ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Whether a redirect from the address `start` may go on to `next`
/// (decision 442): an `https://` address (E-1.23) that passes S-16.24's
/// checks as a provider's redirect does (decision 439); on the start
/// address's own server (scheme, host and port), its scheme may stay.
fn hop_allowed(start: &reqwest::Url, next: &reqwest::Url) -> bool {
    let same_server = start.scheme() == next.scheme()
        && start.host_str() == next.host_str()
        && start.port_or_known_default() == next.port_or_known_default();
    (next.scheme() == "https" || same_server) && crate::chat::online::allowed(Some(start), next)
}

/// The redirect rule of a download: at most [`MAX_REDIRECTS`] hops, each
/// one [`hop_allowed`].
fn redirects() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        let Some(start) = attempt.previous().first().cloned() else {
            return attempt.stop();
        };
        if attempt.previous().len() > MAX_REDIRECTS {
            let error = format!("more than {MAX_REDIRECTS} redirects");
            attempt.error(error)
        } else if hop_allowed(&start, attempt.url()) {
            attempt.follow()
        } else {
            let error = format!(
                "a redirect to {} is not allowed (only https:// addresses off this computer and the home network)",
                attempt.url()
            );
            attempt.error(error)
        }
    })
}

/// Whether `generated_at` is more than 7 days ago; a time that cannot be
/// read counts as old.
fn is_old(generated_at: &str) -> bool {
    let Ok(at) =
        time::OffsetDateTime::parse(generated_at, &time::format_description::well_known::Rfc3339)
    else {
        return true;
    };
    let age = time::OffsetDateTime::now_utc() - at;
    age > time::Duration::try_from(MAX_AGE).unwrap_or(time::Duration::MAX)
}

#[cfg(test)]
#[path = "sheet-tests.rs"]
mod tests;
