//! The model server options that depend on its build, read from its
//! `--help` (S-11.13): flash attention (S-11.8) and the start-up defaults
//! (S-11.11), checked through the command lines the fake llama-server
//! records.

use gateway_fakes::llama::{self, Control, Mode, RunRecord, Start};

use super::tests::{Setup, finish, launch, runs, setup, slots_dir, wait_for_list, wait_for_log};

/// The `--help` runs of the fake.
fn help_runs(setup: &Setup) -> Vec<RunRecord> {
    llama::runs(&setup.state)
        .unwrap()
        .into_iter()
        .filter(|run| run.args.mode == Mode::Help)
        .collect()
}

/// What each serving start was given after `--fit on`.
fn build_options(setup: &Setup) -> Vec<Vec<String>> {
    runs(setup)
        .into_iter()
        .map(|run| {
            let argv: Vec<String> = run
                .args
                .argv
                .iter()
                .map(|arg| arg.replace('\\', "/"))
                .collect();
            let fit = argv
                .windows(2)
                .position(|pair| pair == ["--fit", "on"])
                .unwrap();
            argv[fit + 2..].to_vec()
        })
        .collect()
}

/// A control file whose `--help` prints `help`.
fn with_help(help: &str) -> Control {
    Control {
        help: Some(help.to_owned()),
        ..Control::every_start(Start::default())
    }
}

#[test]
fn s11_13_s11_8_s11_11_the_help_is_read_once_and_the_options_it_lists_are_given() {
    let setup = setup(
        "build_options_from_the_help",
        &Control::default(),
        &[("first", ""), ("second", "")],
        "",
    );
    let slots = slots_dir(&setup.home);
    assert!(!slots.exists());
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["first", "second"]);
    // One program file, two models: its help is read once.
    let helps = help_runs(&setup);
    assert_eq!(helps.len(), 1, "{helps:?}");
    assert_eq!(helps[0].args.argv, ["--help"]);
    let slots_text = slots.display().to_string().replace('\\', "/");
    let expected = [
        "--flash-attn",
        "on",
        "--metrics",
        "--no-context-shift",
        "--slot-save-path",
        &slots_text,
    ];
    assert_eq!(build_options(&setup), [expected, expected]);
    assert!(slots.is_dir());
    assert!(slots.is_absolute());
    finish(setup, gateway);
}

#[test]
fn s11_13_s11_8_s11_11_a_bare_flash_attention_option_and_options_not_listed() {
    // An older build: `--flash-attn` takes no value, and the help has no
    // `--no-context-shift` or `--slot-save-path`.
    let help = "\
-h,    --help, --usage                  print usage and exit
-fa,   --flash-attn                     enable Flash Attention (default: disabled)
--metrics                               enable prometheus compatible metrics endpoint
";
    let setup = setup("bare_flash_attention", &with_help(help), &[("m", "")], "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    assert_eq!(build_options(&setup), [["--flash-attn", "--metrics"]]);
    assert!(!slots_dir(&setup.home).exists());
    finish(setup, gateway);
}

#[test]
fn s11_13_s11_8_s11_11_a_help_without_these_options_gives_only_metrics() {
    let help = "--jinja                                 use jinja template for chat\n";
    let setup = setup("help_without_options", &with_help(help), &[("m", "")], "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    assert_eq!(build_options(&setup), [["--metrics"]]);
    finish(setup, gateway);
}

#[test]
fn s11_13_s11_8_s11_11_a_help_that_cannot_be_read_gives_flash_attention_and_metrics_only() {
    // A help that prints nothing cannot be read: S-11.8's option is given as
    // if the build had it, S-11.11's defaults other than `--metrics` are not.
    let setup = setup("help_unread", &with_help(""), &[("m", "")], "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    assert_eq!(build_options(&setup), [["--flash-attn", "on", "--metrics"]]);
    let log = wait_for_log(&setup.home, "from its --help (it printed nothing)");
    assert!(log.contains("could not read the options of"), "{log}");
    assert!(!slots_dir(&setup.home).exists());
    finish(setup, gateway);
}
