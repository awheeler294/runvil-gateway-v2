//! The command line (C-3.6). The MVP has `--version` and `--help`; both
//! answer before any file is touched (the owner's sprint-1 answer).

use std::ffi::OsString;
use std::process::ExitCode;

/// The program's name, as `--version` prints it.
pub(crate) const PROGRAM: &str = "runvil-gateway";

/// What the command line asks for.
#[derive(Debug, PartialEq)]
pub(crate) enum Asked {
    /// Serve.
    Serve,
    /// The answer was printed (`--version`, `--help`, or a usage error);
    /// exit with this status.
    Exit(ExitCode),
}

/// Reads the command line `args` (the program's own path first) and prints
/// any answer it asks for.
pub(crate) fn read(args: impl IntoIterator<Item = OsString>) -> Asked {
    let command = clap::Command::new(PROGRAM)
        .bin_name(PROGRAM)
        .display_name(PROGRAM)
        .version(env!("CARGO_PKG_VERSION"))
        .about("The Runvil Gateway: serves local models to Runvil Workshop and other programs.");
    match command.try_get_matches_from(args) {
        Ok(_) => Asked::Serve,
        Err(error) => {
            // Standard output may be missing; there is nowhere else to say it.
            let _ = error.print();
            if error.use_stderr() {
                Asked::Exit(ExitCode::from(2))
            } else {
                Asked::Exit(ExitCode::SUCCESS)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::process::ExitCode;

    use super::{Asked, read};

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn no_arguments_serve() {
        assert_eq!(read(args(&["runvil-gateway.exe"])), Asked::Serve);
    }

    #[test]
    fn version_and_help_exit_with_success() {
        assert_eq!(
            read(args(&["x", "--version"])),
            Asked::Exit(ExitCode::SUCCESS)
        );
        assert_eq!(read(args(&["x", "--help"])), Asked::Exit(ExitCode::SUCCESS));
    }

    #[test]
    fn unknown_arguments_are_a_usage_error() {
        assert_eq!(read(args(&["x", "--nope"])), Asked::Exit(ExitCode::from(2)));
    }
}
