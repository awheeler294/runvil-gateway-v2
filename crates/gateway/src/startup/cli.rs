//! The command line (C-3.6): `--version`, `--help`, `--config <PATH>` (C-12.1), `--profile
//! <NAME>` (C-12.2), `--no-tray`, `--print-url`, `--browser`, `--login` and the `diagnostics`
//! subcommand (S-1.27), which takes `--config` too, before or after it. `--version`, `--help`
//! and `diagnostics` answer before any file is written or the log is touched (S-1.1 step 1;
//! the owner's sprint-1 answer).

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Arg, ArgAction};

/// The program's name, as `--version` prints it.
pub(crate) const PROGRAM: &str = "runvil-gateway";

/// What the command line asks of a launch that serves, or that finds a
/// Gateway already serving (C-3.5, C-3.6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one independent on-or-off option of the command line (C-3.6)"
)]
pub(crate) struct Launch {
    /// `--print-url`: print the Settings URL on a line of its own.
    pub(crate) print_url: bool,
    /// `--browser`: open the Settings page in the default browser.
    pub(crate) browser: bool,
    /// `--login`: the launch came from the login entry; never open a
    /// browser.
    pub(crate) login: bool,
    /// `--no-tray`: serve headless, with no tray icon.
    pub(crate) no_tray: bool,
}

/// What the command line asks for.
#[derive(Debug, PartialEq)]
pub(crate) enum Asked {
    /// Serve, or hand over to the Gateway already serving.
    Serve(Launch),
    /// Print the `diagnostics` report and exit (S-1.27).
    Diagnostics,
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

/// The command line as read, before anything is printed: the test
/// safeguard needs `--config` before the command line is answered.
#[derive(Debug)]
pub(crate) struct CommandLine(Result<clap::ArgMatches, clap::Error>);

/// The command line's definition.
fn command() -> clap::Command {
    clap::Command::new(PROGRAM)
        .bin_name(PROGRAM)
        .display_name(PROGRAM)
        .version(env!("CARGO_PKG_VERSION"))
        // C-3.6 has `--help` but no `help` subcommand: it is an unknown
        // argument.
        .disable_help_subcommand(true)
        .about("The Runvil Gateway: serves local models to Runvil Workshop and other programs.")
        .arg(
            Arg::new("config")
                .long("config")
                .value_name("PATH")
                .value_parser(clap::value_parser!(PathBuf))
                .global(true)
                .help("Use this settings file instead of looking for gateway.toml"),
        )
        .arg(
            Arg::new("profile")
                .long("profile")
                .value_name("NAME")
                .help("Start with this profile for this run, without saving it as the selection"),
        )
        .arg(flag(
            "no-tray",
            "Serve without a tray icon; Ctrl+C stops the Gateway cleanly",
        ))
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
        ))
        .subcommand(clap::Command::new(DIAGNOSTICS).about(
            "Print a read-only JSON report of where the Gateway keeps its files and whether one runs, then exit",
        ))
}

/// The `diagnostics` subcommand's name (C-3.6, S-1.27).
const DIAGNOSTICS: &str = "diagnostics";

/// Reads the command line `args` (the program's own path first), printing
/// nothing yet.
pub(crate) fn parse(args: impl IntoIterator<Item = OsString>) -> CommandLine {
    CommandLine(command().try_get_matches_from(args))
}

impl CommandLine {
    /// `--config`'s value, when given (C-12.1).
    pub(crate) fn config(&self) -> Option<PathBuf> {
        self.0
            .as_ref()
            .ok()
            .and_then(|matches| matches.get_one::<PathBuf>("config").cloned())
    }

    /// `--profile`'s value, when given (C-12.2, S-1.2): the profile for
    /// this run only.
    pub(crate) fn profile(&self) -> Option<String> {
        self.0
            .as_ref()
            .ok()
            .and_then(|matches| matches.get_one::<String>("profile").cloned())
    }

    /// What the command line asks for, printing any answer it asks for.
    pub(crate) fn answer(self) -> Asked {
        match self.0 {
            Ok(matches) if matches.subcommand_name() == Some(DIAGNOSTICS) => Asked::Diagnostics,
            Ok(matches) => Asked::Serve(Launch {
                print_url: matches.get_flag("print-url"),
                browser: matches.get_flag("browser"),
                login: matches.get_flag("login"),
                no_tray: matches.get_flag("no-tray"),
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
}

/// Reads the command line `args` (the program's own path first) and prints
/// any answer it asks for.
#[cfg(test)]
fn read(args: impl IntoIterator<Item = OsString>) -> Asked {
    parse(args).answer()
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
    fn print_url_browser_and_login_are_read() {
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
    fn c12_1_config_names_the_settings_file() {
        let parsed = super::parse(args(&["x", "--config", "my.toml", "--browser"]));
        assert_eq!(parsed.config(), Some(std::path::PathBuf::from("my.toml")));
        assert_eq!(
            parsed.answer(),
            Asked::Serve(Launch {
                browser: true,
                ..Launch::default()
            })
        );
        assert_eq!(super::parse(args(&["x"])).config(), None);
        assert_eq!(
            read(args(&["x", "--config"])),
            Asked::Exit(ExitCode::from(2))
        );
    }

    #[test]
    fn c12_2_s1_2_profile_names_the_profile_for_this_run() {
        let parsed = super::parse(args(&["x", "--profile", "work"]));
        assert_eq!(parsed.profile().as_deref(), Some("work"));
        assert_eq!(parsed.answer(), Asked::Serve(Launch::default()));
        assert_eq!(super::parse(args(&["x"])).profile(), None);
        assert_eq!(
            read(args(&["x", "--profile"])),
            Asked::Exit(ExitCode::from(2))
        );
    }

    #[test]
    fn c3_6_no_tray_is_read() {
        assert_eq!(
            read(args(&["x", "--no-tray", "--login"])),
            Asked::Serve(Launch {
                no_tray: true,
                login: true,
                ..Launch::default()
            })
        );
    }

    #[test]
    fn s1_27_diagnostics_is_a_subcommand_taking_config_before_or_after() {
        for list in [
            &["x", "diagnostics"][..],
            &["x", "diagnostics", "--config", "my.toml"],
            &["x", "--config", "my.toml", "diagnostics"],
        ] {
            let parsed = super::parse(args(list));
            let config = parsed.config();
            assert_eq!(parsed.answer(), Asked::Diagnostics, "{list:?}");
            if list.len() > 2 {
                assert_eq!(config, Some(std::path::PathBuf::from("my.toml")));
            }
        }
        assert_eq!(
            read(args(&["x", "diagnostics", "--nope"])),
            Asked::Exit(ExitCode::from(2))
        );
    }

    /// C-3.6 lists no `help` subcommand, so it is an unknown argument and
    /// `--help` does not offer it.
    #[test]
    fn c3_6_there_is_no_help_subcommand() {
        assert_eq!(read(args(&["x", "help"])), Asked::Exit(ExitCode::from(2)));
        assert_eq!(
            read(args(&["x", "help", "diagnostics"])),
            Asked::Exit(ExitCode::from(2))
        );
        let usage = super::command().render_help().to_string();
        assert!(
            !usage
                .lines()
                .any(|line| line.trim_start().starts_with("help")),
            "{usage}"
        );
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
