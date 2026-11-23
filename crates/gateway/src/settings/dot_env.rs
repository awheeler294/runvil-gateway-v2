//! The `.env` file beside the settings file (S-2.3): values for `${NAME}`
//! references, which the Gateway loads into its environment before reading
//! the settings; variables already set win. The Gateway never writes it.
//!
//! The file is read with `dotenvy`, as REQUIREMENTS.md R-7 asks (the
//! owner's answer, 2026-11-21; OVERNIGHT-DECISIONS.md 88 and 139):
//! `NAME=value` lines (`export ` before them allowed; a name is letters,
//! digits, `_` and `.`, not starting with a digit), blank and `#` lines
//! skipped, a `# note` after a value dropped, `'...'` taken as written,
//! escapes (`\"`, `\\`, `\$`, `\n`) outside single quotes, `$NAME` and
//! `${NAME}` replaced by the variable (from the environment, else the
//! file's earlier lines), and a quoted value may span lines. A byte-order
//! mark at the start is skipped. Any line dotenvy refuses (or a value
//! holding NUL) makes the configuration invalid, naming the file and the
//! line.

use std::borrow::Cow;
use std::cell::Cell;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// The `.env` file's name.
pub(crate) const FILE_NAME: &str = ".env";

/// What `.env` holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct DotEnv {
    /// Its variables, in order.
    pub(crate) values: Vec<(String, String)>,
    /// A problem for each line that cannot be read, or for the file.
    pub(crate) problems: Vec<String>,
}

/// The `.env` file beside the settings file `settings_file`.
pub(crate) fn beside(settings_file: &Path) -> PathBuf {
    settings_file.with_file_name(FILE_NAME)
}

/// Reads the `.env` file at `path`; one that is not there holds nothing.
/// A network or device path, a drive with no device now, or a file over
/// 1 MiB is never read: it cannot be read (S-2.18).
pub(crate) fn read(path: &Path) -> DotEnv {
    match super::network::read_capped(path) {
        Ok(text) => parse(path, &text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => DotEnv::default(),
        Err(error) => DotEnv {
            values: Vec::new(),
            problems: vec![cannot_read(path, &error)],
        },
    }
}

/// The problem for a `.env` at `path` that cannot be read.
fn cannot_read(path: &Path, error: &dyn std::error::Error) -> String {
    format!("{FILE_NAME} ({}) cannot be read: {error}", path.display())
}

/// The variables in `text`, read from `path`.
pub(crate) fn parse(path: &Path, text: &str) -> DotEnv {
    let mut read = DotEnv::default();
    // Notepad and other editors may begin the file with a byte-order mark;
    // dotenvy's iterator keeps it.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // dotenvy refuses a last line ending in a space but no line end.
    let text = if text.is_empty() || text.ends_with('\n') {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(format!("{text}\n"))
    };
    let feed = LineFeed::new(text.as_bytes());
    let problem = |line: usize| {
        format!(
            "{FILE_NAME} ({}) line {line}: expected NAME=value",
            path.display()
        )
    };
    for item in dotenvy::from_read_iter(&feed) {
        match item {
            Ok((name, value)) if !value.contains('\0') => read.values.push((name, value)),
            Ok(_) => read.problems.push(problem(feed.line())),
            Err(dotenvy::Error::LineParse(refused, _)) => {
                read.problems.push(problem(feed.first_line_of(&refused)));
            }
            Err(error) => {
                read.problems.push(cannot_read(path, &error));
                break;
            }
        }
    }
    read
}

/// The file's text handed to dotenvy one line per read, so the line it is
/// at is known: it reads through a buffer that asks for more only once it
/// has used up what it was given.
#[derive(Debug)]
struct LineFeed<'text> {
    /// The whole text.
    text: &'text [u8],
    /// How many bytes were handed out.
    at: Cell<usize>,
    /// How many line ends were handed out.
    ends: Cell<usize>,
    /// Whether part of a line after the last line end was handed out.
    mid_line: Cell<bool>,
}

impl<'text> LineFeed<'text> {
    /// `text`, nothing handed out yet.
    fn new(text: &'text [u8]) -> Self {
        Self {
            text,
            at: Cell::new(0),
            ends: Cell::new(0),
            mid_line: Cell::new(false),
        }
    }

    /// The number of the last line handed out (from 1).
    fn line(&self) -> usize {
        self.ends.get() + usize::from(self.mid_line.get())
    }

    /// The number of the line where `refused` starts: the text dotenvy
    /// refused, which ends on the last line handed out.
    fn first_line_of(&self, refused: &str) -> usize {
        let ends = refused.matches('\n').count();
        let inner = if refused.ends_with('\n') {
            ends.saturating_sub(1)
        } else {
            ends
        };
        self.line().saturating_sub(inner).max(1)
    }
}

impl Read for &LineFeed<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let at = self.at.get();
        let rest = self.text.get(at..).unwrap_or_default();
        let line = rest
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(rest.len(), |end| end + 1);
        let count = line.min(out.len());
        let (Some(to), Some(from)) = (out.get_mut(..count), rest.get(..count)) else {
            return Ok(0);
        };
        to.copy_from_slice(from);
        self.at.set(at + count);
        // Each read hands out at most one line end, as its last byte.
        if from.ends_with(b"\n") {
            self.ends.set(self.ends.get() + 1);
            self.mid_line.set(false);
        } else if count > 0 {
            self.mid_line.set(true);
        }
        Ok(count)
    }
}

#[cfg(test)]
#[path = "dot_env-tests.rs"]
mod tests;
