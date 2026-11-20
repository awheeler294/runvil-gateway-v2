//! The command line (C-3.6). The MVP has `--version`, `--help`,
//! `--print-url`, `--browser` and `--login`; `--version` and `--help`
//! answer before any file is touched (the owner's sprint-1 answer).

use std::ffi::OsString;
use std::process::ExitCode;

use clap::{Arg, ArgAction};

/// The program's name, as `--version` prints it.
pub(crate) const PROGRAM: &str = "runvil-gateway";

/// What the command line asks of a launch that serves, or that finds a
/// Gateway already serving (C-3.5, C-3.6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Launch {
    /// `--print-url`: print the Settings URL on a line of its own.
    pub(crate) print_url: bool,
    /// `--browser`: open the Settings page in the default browser.
    pub(crate) browser: bool,
    /// `--login`: the launch came from the login entry; never open a
    /// browser.
    pub(crate) login: bool,
}

/// What the command line asks for.
#[derive(Debug, PartialEq)]
pub(crate) enum Asked {
    /// Serve, or hand over to the Gateway already serving.
    Serve(Launch),
    /// The answer was printed (`--version`, `--help`, or a usage error);
    /// exit with this status.
    Exit(ExitCode),
}

/// A flag that takes no value.
fn flag(name: &'static str, help: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .action(ArgAction::SetTrue)
        .help(help)
}

/// Reads the command line `args` (the program's own path first) and prints
/// any answer it asks for.
pub(crate) fn read(args: impl IntoIterator<Item = OsString>) -> Asked {
    let command = clap::Command::new(PROGRAM)
        .bin_name(PROGRAM)
        .display_name(PROGRAM)
        .version(env!("CARGO_PKG_VERSION"))
        .about("The Runvil Gateway: serves local models to Runvil Workshop and other programs.")
        .arg(flag(
            "print-url",
            "Print the Settings page's sign-in URL once serving (or the running Gateway's)",
        ))
        .arg(flag(
            "browser",
            "Open the Settings page in the default browser once serving",
        ))
        .arg(flag(
            "login",
            "Started by the login entry (Launch at Login): never open a browser",
        ));
    match command.try_get_matches_from(args) {
        Ok(matches) => Asked::Serve(Launch {
            print_url: matches.get_flag("print-url"),
            browser: matches.get_flag("browser"),
            login: matches.get_flag("login"),
        }),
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

    use super::{Asked, Launch, read};

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn no_arguments_serve() {
        assert_eq!(
            read(args(&["runvil-gateway.exe"])),
            Asked::Serve(Launch::default())
        );
    }

    #[test]
    fn c3_6_print_url_browser_and_login_are_read() {
        assert_eq!(
            read(args(&["x", "--print-url"])),
            Asked::Serve(Launch {
                print_url: true,
                ..Launch::default()
            })
        );
        assert_eq!(
            read(args(&["x", "--browser", "--login"])),
            Asked::Serve(Launch {
                browser: true,
                login: true,
                ..Launch::default()
            })
        );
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
        assert_eq!(
            read(args(&["x", "--browser=yes"])),
            Asked::Exit(ExitCode::from(2))
        );
    }
}
