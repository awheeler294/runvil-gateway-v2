//! The change log's file (E-1.19): one JSON object per line, appended,
//! held to the newest [`KEPT`] lines and under its size cap (the oldest go
//! first; the file is then written again through the safe writer, S-2.33).
//! Nothing reads more than the cap: a file grown past it by hand is read
//! from its newest whole lines only.

use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;

use super::KEPT;

/// The newest whole lines of `path` within `cap` bytes, and the file's
/// whole length; nothing when there is no file.
///
/// # Errors
///
/// When the file exists but cannot be read.
pub(super) fn tail(path: &Path, cap: usize) -> io::Result<(Vec<u8>, u64)> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), 0)),
        Err(error) => return Err(error),
    };
    let length = file.metadata()?.len();
    let cap = u64::try_from(cap).unwrap_or(u64::MAX);
    let start = length.saturating_sub(cap);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(cap).read_to_end(&mut bytes)?;
    if start > 0 {
        // The first line read may be cut: it starts after the first break.
        let cut = bytes
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(bytes.len(), |at| at + 1);
        bytes.drain(..cut);
    }
    Ok((bytes, length))
}

/// The lines of `bytes` that are not empty.
pub(super) fn lines(bytes: &[u8]) -> Vec<&[u8]> {
    bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .collect()
}

/// Adds `line` to the log at `path`, held under `cap` bytes and [`KEPT`]
/// lines.
///
/// # Errors
///
/// When the file cannot be read or written.
pub(super) fn append(path: &Path, cap: usize, line: &str) -> io::Result<()> {
    let (had, length) = tail(path, cap)?;
    let kept = lines(&had);
    let length = usize::try_from(length).unwrap_or(usize::MAX);
    // A line cut short (a stop while writing) keeps its own line.
    let start = if length == 0 || had.ends_with(b"\n") {
        ""
    } else {
        "\n"
    };
    let adds = start.len() + line.len() + 1;
    if kept.len() < KEPT && length.saturating_add(adds) <= cap {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        return file.write_all(format!("{start}{line}\n").as_bytes());
    }
    let mut kept = kept;
    kept.push(line.as_bytes());
    let mut size: usize = kept.iter().map(|line| line.len() + 1).sum();
    let mut first = 0;
    while kept.len() - first > 1 && (kept.len() - first > KEPT || size > cap) {
        size -= kept[first].len() + 1;
        first += 1;
    }
    let mut text = kept[first..].join(&b"\n"[..]);
    text.push(b'\n');
    crate::settings::safe_write::replace(path, &text)
}
