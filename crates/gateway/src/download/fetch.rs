//! Fetching one file over plain HTTP (S-18.3), resuming and retrying it
//! (S-18.4), and checking it (S-18.5).
//!
//! The data goes to `<target>.part`. An existing `.part` file's length is
//! where the download picks up (`Range: bytes=<length>-`); one longer than
//! the listed size is deleted first, and an answer 200 (the range ignored)
//! empties it. A 206 whose `Content-Range` does not start at that length,
//! or names another total, is not used: the `.part` file is deleted and the
//! try counts as failed, so the next one starts over. An empty file is
//! made without fetching anything. When the listed length has arrived, the file is checked: its
//! SHA-256, when the list gives one, is worked out from the whole file and
//! compared letter case aside; otherwise only its length counts. Then it is
//! renamed into place. At most 4 tries, waiting 0.5, 1.0 and 1.5 seconds
//! before the second, third and fourth; a dropped connection, a body of the
//! wrong length and an HTTP error other than 401, 403 and 404 are retried,
//! a failed checksum is not.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::CONTENT_RANGE;
use sha2::{Digest as _, Sha256};

use super::hub::{Hub, encode_path};
use super::list::{RepoFile, no_answer, status_text};
use crate::llama::github::chain;
use crate::llama::place::retried;
use crate::llama::server::CANCELLED;

/// The most tries per file (S-18.4).
pub(crate) const TRIES: usize = 4;

/// The waits before the second, third and fourth try (S-18.4).
const WAITS: [Duration; TRIES - 1] = [
    Duration::from_millis(500),
    Duration::from_millis(1000),
    Duration::from_millis(1500),
];

/// One file to fetch.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wanted<'a> {
    /// `org/repo`.
    pub(crate) repo: &'a str,
    /// The file, as the list gives it.
    pub(crate) file: &'a RepoFile,
    /// Where it goes.
    pub(crate) target: &'a Path,
}

/// How one try ended when it did not bring the file.
enum Failure {
    /// Worth another try.
    Retry(String),
    /// Final: not retried.
    Final(String),
}

/// `<target>.part`, the unfinished file (S-18.1).
pub(crate) fn part_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

/// The length of the file at `path`, 0 when there is none.
fn length(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |meta| meta.len())
}

/// Fetches `wanted` from `hub`, telling `progress` how many of its bytes
/// are on the computer as they arrive (counted again from the `.part` file
/// at each try). Once the file has passed its check, `place` says whether
/// it may still be renamed into place: when it says no (its download was
/// cancelled meanwhile), the checked `.part` file is kept for next time and
/// the answer is [`CANCELLED`].
pub(crate) async fn fetch(
    hub: &Hub,
    wanted: Wanted<'_>,
    progress: &mut dyn FnMut(u64),
    place: &dyn Fn() -> bool,
) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..TRIES {
        if let Some(wait) = attempt.checked_sub(1).and_then(|i| WAITS.get(i)) {
            tokio::time::sleep(*wait).await;
        }
        match try_once(hub, wanted, progress).await {
            Ok(()) => return check_and_place(wanted, place),
            Err(Failure::Final(reason)) => return Err(reason),
            Err(Failure::Retry(reason)) => {
                tracing::warn!("downloading {}: {reason}; trying again", wanted.file.path);
                last = reason;
            }
        }
    }
    Err(format!(
        "downloading {} gave up after {TRIES} tries: {last}",
        wanted.file.path
    ))
}

/// One try: brings `<target>.part` to the listed length.
async fn try_once(
    hub: &Hub,
    wanted: Wanted<'_>,
    progress: &mut dyn FnMut(u64),
) -> Result<(), Failure> {
    let part = part_path(wanted.target);
    let size = wanted.file.size;
    let saving = |error: io::Error| Failure::Final(format!("saving {}: {error}", part.display()));
    let mut have = length(&part);
    if have > size {
        fs::remove_file(&part).map_err(saving)?;
        have = 0;
    }
    progress(have);
    if have == size {
        if size == 0 {
            // An empty file: nothing to fetch, but a file to place.
            File::create(&part).map_err(saving)?;
        }
        return Ok(());
    }
    let url = format!(
        "{}/{}/resolve/main/{}",
        hub.base(),
        wanted.repo,
        encode_path(&wanted.file.path)
    );
    let mut response = hub
        .get(&url, Some(have))
        .await
        .map_err(|reason| Failure::Retry(no_answer(&reason)))?;
    let status = response.status();
    let mut out = match status {
        StatusCode::PARTIAL_CONTENT if !continues(&response, have, size) => {
            // Not the rest of the `.part` file: the next try starts over.
            drop(response);
            fs::remove_file(&part).map_err(saving)?;
            return Err(Failure::Retry(format!(
                "Hugging Face answered a range that does not start at byte {have} of {size}"
            )));
        }
        StatusCode::PARTIAL_CONTENT if have > 0 => OpenOptions::new().append(true).open(&part),
        StatusCode::OK | StatusCode::PARTIAL_CONTENT => {
            have = 0;
            File::create(&part)
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => {
            return Err(Failure::Final(status_text(wanted.repo, status)));
        }
        _ => return Err(Failure::Retry(status_text(wanted.repo, status))),
    }
    .map_err(saving)?;
    progress(have);
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(error) => return Err(Failure::Retry(no_answer(&chain(&error)))),
        };
        let room = size - have;
        let take = chunk.len().min(usize::try_from(room).unwrap_or(usize::MAX));
        out.write_all(chunk.get(..take).unwrap_or_default())
            .map_err(saving)?;
        have += take as u64;
        progress(have);
        if take < chunk.len() {
            // Longer than listed: the extra bytes are not kept.
            drop(out);
            let _ = fs::remove_file(&part);
            return Err(Failure::Retry("download ended early".to_owned()));
        }
    }
    out.sync_all().map_err(saving)?;
    if have == size {
        Ok(())
    } else {
        Err(Failure::Retry("download ended early".to_owned()))
    }
}

/// Whether a 206 `response` continues a `.part` file of `have` bytes of a
/// `size`-byte file: its `Content-Range` is `bytes <have>-<end>/<size>` (or
/// `/*`, the total not given).
fn continues(response: &reqwest::Response, have: u64, size: u64) -> bool {
    let Some(range) = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Some((span, total)) = range
        .trim()
        .strip_prefix("bytes ")
        .and_then(|rest| rest.split_once('/'))
    else {
        return false;
    };
    let start = span
        .split_once('-')
        .and_then(|(start, _)| start.trim().parse::<u64>().ok());
    start == Some(have) && (total.trim() == "*" || total.trim().parse::<u64>().ok() == Some(size))
}

/// Checks the finished `.part` file (S-18.5) and renames it into place when
/// `place` allows.
fn check_and_place(wanted: Wanted<'_>, place: &dyn Fn() -> bool) -> Result<(), String> {
    let part = part_path(wanted.target);
    if let Some(listed) = &wanted.file.sha256 {
        let found =
            sha256_of(&part).map_err(|error| format!("saving {}: {error}", part.display()))?;
        if !found.eq_ignore_ascii_case(listed) {
            let _ = fs::remove_file(&part);
            return Err(format!(
                "{} failed its checksum (expected sha256 {listed}, got {found}); the download was discarded",
                wanted.file.path
            ));
        }
    }
    if !place() {
        return Err(CANCELLED.to_owned());
    }
    // An antivirus scan or an indexer may hold the new file for a moment
    // (S-13.14's retries, as the llama.cpp install does).
    retried(|| fs::rename(&part, wanted.target))
        .map_err(|error| format!("saving {}: {error}", wanted.target.display()))
}

/// The SHA-256 of the file at `path`, in lower-case hex.
pub(crate) fn sha256_of(path: &Path) -> io::Result<String> {
    use std::fmt::Write as _;
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(buffer.get(..read).unwrap_or_default());
    }
    Ok(hasher
        .finalize()
        .iter()
        .fold(String::new(), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        }))
}
