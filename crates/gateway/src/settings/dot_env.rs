//! The `.env` file beside the settings file (S-2.3): values for `${NAME}`
//! references, which the Gateway loads into its environment before reading
//! the settings; variables already set win. The Gateway never writes it.
//!
//! Each line is `NAME=value` (an `export ` before it is allowed), where
//! `NAME` is letters, digits and `_`, not starting with a digit; spaces
//! around the name and the value are removed, and one pair of matching
//! `"` or `'` around the value. Blank lines and lines starting with `#` are
//! skipped, and so is a byte-order mark at the start. Any other line makes the configuration invalid, naming the file
//! and the line (OVERNIGHT-DECISIONS.md 88).

use std::fs;
use std::io;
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
pub(crate) fn read(path: &Path) -> DotEnv {
    match fs::read_to_string(path) {
        Ok(text) => parse(path, &text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => DotEnv::default(),
        Err(error) => DotEnv {
            values: Vec::new(),
            problems: vec![format!(
                "{FILE_NAME} ({}) cannot be read: {error}",
                path.display()
            )],
        },
    }
}

/// The variables in `text`, read from `path`.
pub(crate) fn parse(path: &Path, text: &str) -> DotEnv {
    let mut read = DotEnv::default();
    // Notepad and other editors may begin the file with a byte-order mark.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match variable(line) {
            Some(pair) => read.values.push(pair),
            None => read.problems.push(format!(
                "{FILE_NAME} ({}) line {}: expected NAME=value",
                path.display(),
                index + 1
            )),
        }
    }
    read
}

/// The variable on `line`, if it is written as the module says.
fn variable(line: &str) -> Option<(String, String)> {
    let line = line.strip_prefix("export ").unwrap_or(line);
    let (name, value) = line.split_once('=')?;
    let name = name.trim();
    let mut chars = name.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    if !first_ok || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let value = value.trim();
    let value = ['"', '\'']
        .into_iter()
        .find_map(|quote| {
            value
                .strip_prefix(quote)
                .and_then(|inner| inner.strip_suffix(quote))
        })
        .unwrap_or(value);
    (!value.contains('\0')).then(|| (name.to_owned(), value.to_owned()))
}
