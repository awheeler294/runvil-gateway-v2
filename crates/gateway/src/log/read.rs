//! Reading one log (S-21.6, S-21.7, S-21.9): its last lines, or with a
//! cursor that fits, only the whole lines added since.

use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::time::UNIX_EPOCH;

use schemars::JsonSchema;
use serde::Serialize;

use super::cursor::{self, Cursor, Reset};
use super::lines;
use super::mask::mask;
use super::sources::Source;

/// How much of a log's end a first read looks at (S-21.6).
pub(crate) const WINDOW: u64 = 1024 * 1024;

/// How much a follow read returns at most (S-21.7).
pub(crate) const FOLLOW: u64 = 512 * 1024;

/// The reason given when no log has been written (S-21.9).
pub(crate) const NONE_WRITTEN: &str = "No log files have been written yet.";

/// What a read found (S-21.6, S-21.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    /// Lines were read (perhaps none new).
    Ok,
    /// No log at all, or an empty file.
    Empty,
    /// The file could not be read; `reason` says why.
    Unreadable,
}

/// `GET /admin/logs`'s answer (S-21.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct LogRead {
    /// What was found.
    pub(crate) status: Status,
    /// Why there are no lines, with keys hidden, or null.
    pub(crate) reason: Option<String>,
    /// The log read, or null when there is none.
    pub(crate) source_id: Option<String>,
    /// Its full path, or null.
    pub(crate) path: Option<String>,
    /// The lines, oldest first, prepared as S-21.8 says.
    pub(crate) lines: Vec<String>,
    /// The cursor for the next read, or null.
    pub(crate) cursor: Option<String>,
    /// Whether the read started again from the log's end.
    pub(crate) reset: bool,
    /// Why it started again, or null when the cursor fitted.
    pub(crate) reset_reason: Option<Reset>,
    /// Bytes added since the cursor that were skipped (over 512 KiB).
    pub(crate) dropped_bytes: u64,
    /// Whether lines before these were left out.
    pub(crate) truncated_head: bool,
    /// Whether more whole lines wait for the next read.
    pub(crate) more_pending: bool,
    /// The file's size in bytes.
    pub(crate) size_bytes: u64,
}

impl LogRead {
    /// An answer with no lines.
    fn bare(status: Status, reason: Option<String>, source: Option<&Source>) -> Self {
        Self {
            status,
            reason,
            source_id: source.map(|one| one.id.clone()),
            path: source.map(|one| one.path.clone()),
            lines: Vec::new(),
            cursor: None,
            reset: true,
            reset_reason: Some(Reset::Initial),
            dropped_bytes: 0,
            truncated_head: false,
            more_pending: false,
            size_bytes: 0,
        }
    }

    /// No log files at all (S-21.9).
    pub(crate) fn none_written() -> Self {
        Self::bare(Status::Empty, Some(NONE_WRITTEN.to_owned()), None)
    }

    /// `source` could not be read, for `reason` (keys hidden, S-21.9).
    pub(crate) fn unreadable(source: Option<&Source>, reason: &str, secrets: &[String]) -> Self {
        Self::bare(Status::Unreadable, Some(mask(reason, secrets)), source)
    }
}

/// Reads `source` with the cursor `sent` and at most `wanted` lines,
/// for the run tagged `tag`, hiding `secrets`.
pub(crate) fn read(
    source: &Source,
    (sent, wanted): (Option<&str>, usize),
    tag: u64,
    secrets: &[String],
) -> LogRead {
    match try_read(source, (sent, wanted), tag, secrets) {
        Ok(read) => read,
        Err(error) => LogRead::unreadable(
            Some(source),
            &format!("The log could not be read: {error}"),
            secrets,
        ),
    }
}

/// [`read`], or the reading error.
fn try_read(
    source: &Source,
    (sent, wanted): (Option<&str>, usize),
    tag: u64,
    secrets: &[String],
) -> io::Result<LogRead> {
    let mut file = File::open(&source.path)?;
    let meta = file.metadata()?;
    let size = meta.len();
    let created = meta
        .created()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| {
            u64::try_from(since.as_nanos()).unwrap_or(u64::MAX)
        });
    let mut next = Cursor {
        tag,
        created,
        place: 0,
        source: source.id.clone(),
    };
    let fitted = cursor::fit(sent, &next, size);
    let (from, limit) = match fitted {
        Ok(place) => (place, FOLLOW),
        Err(_) => (0, WINDOW),
    };
    let start = from.max(size.saturating_sub(limit));
    // Lines are only ever taken from a line start: the byte before `start`
    // tells whether it is one, else the next line start is looked for, so
    // the rest of a line (a key's tail, say) never comes back alone. With
    // no line break after `start`, no line starts there yet (`None`).
    let (base, window) = if start > 0 {
        (start - 1, range(&mut file, start - 1, size)?)
    } else {
        (0, range(&mut file, 0, size)?)
    };
    let found = if start > 0 {
        lines::first_line_start(&window)
    } else {
        Some(0)
    };
    let begin = found.map(|at| base + as_u64(at));
    let (raw, used) = lines::whole(found.map_or(&[][..], |at| &window[at..]));
    let mut read = LogRead::bare(
        if size == 0 { Status::Empty } else { Status::Ok },
        None,
        Some(source),
    );
    read.size_bytes = size;
    match (fitted, begin) {
        (Ok(place), None) => {
            // No line starts after the cursor yet: wait for one.
            read.reset = false;
            read.reset_reason = None;
            next.place = place;
        }
        (Ok(place), Some(begin)) => {
            read.reset = false;
            read.reset_reason = None;
            read.dropped_bytes = begin - place;
            let taken = raw.len().min(wanted);
            read.more_pending = raw.len() > wanted;
            let length: usize = raw[..taken].iter().map(|line| line.len() + 1).sum();
            next.place = begin + as_u64(if read.more_pending { length } else { used });
            read.lines = prepared(&raw[..taken], secrets);
        }
        (Err(reason), begin) => {
            // With no line start at all, the cursor points at the end, and
            // the next read skips to the next line start.
            let begin = begin.unwrap_or(size);
            read.reset_reason = Some(reason);
            let skip = raw.len().saturating_sub(wanted);
            read.truncated_head = begin > 0 || skip > 0;
            next.place = begin + as_u64(used);
            read.lines = prepared(&raw[skip..], secrets);
        }
    }
    read.cursor = Some(next.text());
    Ok(read)
}

/// `raw` lines as returned (S-21.8).
fn prepared(raw: &[&[u8]], secrets: &[String]) -> Vec<String> {
    raw.iter()
        .flat_map(|line| lines::prepare(line, secrets))
        .collect()
}

/// The bytes of `file` from `start` to `end`.
pub(crate) fn range(file: &mut File, start: u64, end: u64) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(end.saturating_sub(start))
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// `n` as a `u64`.
fn as_u64(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "read-tests.rs"]
mod tests;
