//! Exporting the logs as one ZIP file (S-21.10), built in memory: each
//! listed log is one member, `llama-server/<file name>` or
//! `gateway/<file name>`, holding at most its last 8 MiB, and no more than
//! 32 MiB for all logs together, starting at a line boundary with
//! `[skipped the first N bytes of this log]` first when its start was left
//! out. Every line is prepared as S-21.8 says. Logs that could not be read
//! or did not fit are named, by member name only, in
//! `EXPORT_WARNINGS.txt`.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{Cursor, Write as _};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::lines;
use super::read::range;
use super::sources::{Limits, Source};

/// The member naming the logs left out.
pub(crate) const WARNINGS: &str = "EXPORT_WARNINGS.txt";

/// The ZIP of `sources`, within `limits`, hiding `secrets`; or why it
/// could not be built.
pub(crate) fn build(
    sources: &[Source],
    limits: &Limits,
    secrets: &[String],
) -> Result<Vec<u8>, String> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut left = limits.total;
    let mut warnings = Vec::new();
    for source in sources {
        let member = format!("{}/{}", source.family.name(), source.label);
        let budget = limits.per_log.min(left);
        if budget == 0 {
            warnings.push(format!(
                "{member}: left out, the export holds at most {} bytes of logs.",
                limits.total
            ));
            continue;
        }
        let Ok(text) = member_text(source, budget, secrets, &mut left) else {
            warnings.push(format!("{member}: could not be read."));
            continue;
        };
        zip.start_file(member, options)
            .map_err(|error| error.to_string())?;
        zip.write_all(text.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    if !warnings.is_empty() {
        zip.start_file(WARNINGS, options)
            .map_err(|error| error.to_string())?;
        let mut text = warnings.join("\n");
        text.push('\n');
        zip.write_all(text.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    zip.finish()
        .map(Cursor::into_inner)
        .map_err(|error| error.to_string())
}

/// The member's text for `source`: its last `budget` bytes at most, from a
/// line boundary; what it takes is counted off `left`.
fn member_text(
    source: &Source,
    budget: u64,
    secrets: &[String],
    left: &mut u64,
) -> std::io::Result<String> {
    let mut file = File::open(&source.path)?;
    let size = file.metadata()?.len();
    let start = size.saturating_sub(budget);
    let begin = if start > 0 {
        let bytes = range(&mut file, start - 1, size)?;
        lines::first_line_start(&bytes).map_or(size, |at| start - 1 + as_u64(at))
    } else {
        0
    };
    let bytes = range(&mut file, begin, size)?;
    let (raw, used) = lines::whole(&bytes);
    *left = left.saturating_sub(as_u64(used));
    let mut text = String::new();
    if begin > 0 {
        let _ = writeln!(text, "[skipped the first {begin} bytes of this log]");
    }
    for line in raw {
        for piece in lines::prepare(line, secrets) {
            text.push_str(&piece);
            text.push('\n');
        }
    }
    Ok(text)
}

/// The export's file name for the time `now` (in UTC):
/// `runvil-gateway-logs-YYYYmmdd-HHMMSS.zip` (S-21.10).
pub(crate) fn file_name(now: time::OffsetDateTime) -> String {
    let now = now.to_offset(time::UtcOffset::UTC);
    format!(
        "runvil-gateway-logs-{:04}{:02}{:02}-{:02}{:02}{:02}.zip",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    )
}

/// `n` as a `u64`.
fn as_u64(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "export-tests.rs"]
mod tests;
