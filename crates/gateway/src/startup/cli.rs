//! The command line (C-3.6): `--version`, `--help`, `--config <PATH>` (C-12.1), `--profile
//! <NAME>` (C-12.2), `--no-tray`, `--print-url`, `--browser`, `--login` and the `diagnostics`
//! subcommand (S-1.27), which takes `--config` too, before or after it. `--version`, `--help`
//! and `diagnostics` answer before any file is written or the log is touched (S-1.1 step 1;
//! the owner's sprint-1 answer). `--install-llama-cpp` (S-1.6) installs llama.cpp and exits,
//! with `--backend` (`auto` too, OVERNIGHT-DECISIONS.md 170), `--llama-tag` and
//! `--confirm-large`, which need it. A usage error prints its reason and the usage text.

use std::ffi::OsString;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::error::ContextKind;
use clap::{Parser, Subcommand};

/// The program's name, as `--version` prints it.
pub(crate) const PROGRAM: &str = "runvil-gateway";

/// The command line's definition (C-3.6), read by clap's derive (spec R-7).
#[derive(Debug, Parser)]
#[command(
    name = PROGRAM,
    bin_name = PROGRAM,
    display_name = PROGRAM,
    version,
    // C-3.6 has `--help` but no `help` subcommand: it is an unknown
    // argument.
    disable_help_subcommand = true,
    about = "The Runvil Gateway: serves local models to Runvil Workshop and other programs."
)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one independent on-or-off option of the command line (C-3.6)"
)]
struct Cli {
    /// `--config <PATH>` (C-12.1), also after `diagnostics`.
    #[arg(
        long,
        value_name = "PATH",
        global = true,
        help = "Use this settings file instead of looking for gateway.toml"
    )]
    config: Option<PathBuf>,
    /// `--profile <NAME>` (C-12.2).
    #[arg(
        long,
        value_name = "NAME",
        help = "Start with this profile for this run, without saving it as the selection"
    )]
    profile: Option<String>,
    /// `--no-tray`.
    #[arg(
        long,
        help = "Serve without a tray icon; Ctrl+C stops the Gateway cleanly"
    )]
    no_tray: bool,
    /// `--print-url`.
    #[arg(
        long,
        help = "Print the Settings page's sign-in URL once serving (or the running Gateway's)"
    )]
    print_url: bool,
    /// `--browser`.
    #[arg(
        long,
        help = "Open the Settings page in the default browser once serving"
    )]
    browser: bool,
    /// `--login`.
    #[arg(
        long,
        help = "Started by the login entry (Launch at Login): never open a browser"
    )]
    login: bool,
    /// `--install-llama-cpp` (S-1.6).
    #[arg(
        long,
        help = "Install llama.cpp's newest official build for this computer into the Gateway's own llama.cpp folder, then exit"
    )]
    install_llama_cpp: bool,
    /// `--backend <BACKEND>` (S-1.6, S-13.6).
    #[arg(
        long,
        value_name = "BACKEND",
        value_parser = crate::llama::choose::check_name,
        requires = "install_llama_cpp",
        help = "With --install-llama-cpp: the build to install: auto, cpu, cuda, rocm, vulkan or metal"
    )]
    backend: Option<String>,
    /// `--llama-tag <TAG>` (S-1.6, S-13.4).
    #[arg(
        long,
        value_name = "TAG",
        requires = "install_llama_cpp",
        help = "With --install-llama-cpp: the llama.cpp release to install, such as b12503 (otherwise the latest)"
    )]
    llama_tag: Option<String>,
    /// `--confirm-large` (S-1.6, S-13.10).
    #[arg(
        long,
        requires = "install_llama_cpp",
        help = "With --install-llama-cpp: allow a download over 1 GB"
    )]
    confirm_large: bool,
    /// The subcommand, if any.
    #[command(subcommand)]
    command: Option<Sub>,
}

/// The subcommands (C-3.6).
#[derive(Debug, Subcommand)]
enum Sub {
    /// `diagnostics` (S-1.27).
    #[command(
        about = "Print a read-only JSON report of where the Gateway keeps its files and whether one runs, then exit"
    )]
    Diagnostics,
}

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

/// What `--install-llama-cpp` is asked for (S-1.6).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Install {
    /// `--backend`: `auto` or one of the five backends.
    pub(crate) backend: Option<String>,
    /// `--llama-tag`: the release; the latest when left out.
    pub(crate) tag: Option<String>,
    /// `--confirm-large`: a download over 1 GB is allowed (S-13.10).
    pub(crate) confirm_large: bool,
}

/// What the command line asks for.
#[derive(Debug, PartialEq)]
pub(crate) enum Asked {
    /// Serve, or hand over to the Gateway already serving.
    Serve(Launch),
    /// Print the `diagnostics` report and exit (S-1.27).
    Diagnostics,
    /// Install llama.cpp and exit (S-1.6).
    InstallLlama(Install),
    /// The answer was printed (`--version`, `--help`, or a usage error);
    /// exit with this status.
    Exit(ExitCode),
}

/// The command line as read, before anything is printed: the test
/// safeguard needs `--config` before the command line is answered.
#[derive(Debug)]
pub(crate) struct CommandLine(Result<Cli, clap::Error>);

/// The command line's definition, as clap builds it.
fn command() -> clap::Command {
    <Cli as clap::CommandFactory>::command()
}

/// Reads the command line `args` (the program's own path first), printing
/// nothing yet.
pub(crate) fn parse(args: impl IntoIterator<Item = OsString>) -> CommandLine {
    CommandLine(Cli::try_parse_from(args))
}

impl CommandLine {
    /// `--config`'s value, when given (C-12.1).
    pub(crate) fn config(&self) -> Option<PathBuf> {
        self.0.as_ref().ok().and_then(|cli| cli.config.clone())
    }

    /// `--profile`'s value, when given (C-12.2, S-1.2): the profile for
    /// this run only.
    pub(crate) fn profile(&self) -> Option<String> {
        self.0.as_ref().ok().and_then(|cli| cli.profile.clone())
    }

    /// What the command line asks for, printing any answer it asks for.
    pub(crate) fn answer(self) -> Asked {
        match self.0 {
            Ok(Cli {
                command: Some(Sub::Diagnostics),
                ..
            }) => Asked::Diagnostics,
            Ok(cli) if cli.install_llama_cpp => Asked::InstallLlama(Install {
                backend: cli.backend,
                tag: cli.llama_tag,
                confirm_large: cli.confirm_large,
            }),
            Ok(cli) => Asked::Serve(Launch {
                print_url: cli.print_url,
                browser: cli.browser,
                login: cli.login,
                no_tray: cli.no_tray,
            }),
            Err(error) => {
                // Standard output may be missing; there is nowhere else to say it.
                let _ = error.print();
                if error.use_stderr() {
                    // S-1.6: the reason and the usage text; clap leaves the
                    // usage out of some errors (a missing or refused value).
                    if error.get(ContextKind::Usage).is_none() {
                        let usage = command().render_usage();
                        let mut stderr = std::io::stderr().lock();
                        let _ = writeln!(stderr, "\n{usage}");
                    }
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

    use super::{Asked, Install, Launch, read};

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
    fn s1_6_install_options_are_read() {
        assert_eq!(
            read(args(&["x", "--install-llama-cpp"])),
            Asked::InstallLlama(Install::default())
        );
        assert_eq!(
            read(args(&[
                "x",
                "--install-llama-cpp",
                "--backend",
                "cuda",
                "--llama-tag",
                "b12503",
                "--confirm-large",
            ])),
            Asked::InstallLlama(Install {
                backend: Some("cuda".to_owned()),
                tag: Some("b12503".to_owned()),
                confirm_large: true,
            })
        );
        // `auto` is accepted (OVERNIGHT-DECISIONS.md 170).
        assert_eq!(
            read(args(&["x", "--install-llama-cpp", "--backend", "auto"])),
            Asked::InstallLlama(Install {
                backend: Some("auto".to_owned()),
                ..Install::default()
            })
        );
    }

    #[test]
    fn s1_6_missing_value_unknown_backend_or_no_install_is_a_usage_error() {
        for list in [
            &["x", "--install-llama-cpp", "--backend"][..],
            &["x", "--install-llama-cpp", "--llama-tag"],
            &["x", "--install-llama-cpp", "--backend", "sycl"],
            &["x", "--install-llama-cpp", "--backend", "CPU"],
            &["x", "--backend", "cpu"],
            &["x", "--llama-tag", "b1"],
            &["x", "--confirm-large"],
        ] {
            assert_eq!(read(args(list)), Asked::Exit(ExitCode::from(2)), "{list:?}");
        }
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
