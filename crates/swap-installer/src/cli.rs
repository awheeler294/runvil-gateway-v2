//! The command line: `swap-installer [--yes] [FOLDER]`. A folder dragged
//! onto the file arrives as `FOLDER`. Without `--yes` it asks in message
//! boxes; `--yes` puts the new Gateway in without asking (it never
//! switches back, never waits for a running program and never copies the
//! `.runvil` folder) and writes the result to its output, with no window.

use std::ffi::OsString;
use std::path::PathBuf;

/// How to call it.
pub const USAGE: &str = "usage: swap-installer [--yes] [RUNVIL FOLDER]\n  --yes  put the new \
                          Gateway in without asking (never switches back, never copies .runvil)";

/// What the command line asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Args {
    /// The Runvil folder given.
    pub folder: Option<PathBuf>,
    /// Put the new Gateway in without asking.
    pub yes: bool,
}

/// Reads the arguments after the program's name.
///
/// # Errors
///
/// An unknown option or a second folder, as a sentence.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
    let mut parsed = Args::default();
    for arg in args {
        if arg == "--yes" {
            parsed.yes = true;
        } else if arg.to_string_lossy().starts_with('-') {
            return Err(format!("unknown option {}", arg.to_string_lossy()));
        } else if parsed.folder.is_some() {
            return Err("only one Runvil folder can be given".to_owned());
        } else {
            parsed.folder = Some(PathBuf::from(arg));
        }
    }
    Ok(parsed)
}
