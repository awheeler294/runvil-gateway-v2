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

/// What each serving start was given after the fixed start (S-1.7) and
/// `--fit on`, which is given only when the build's help lists it or
/// cannot be read (S-11.3, S-11.13).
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
            let fixed = argv.iter().position(|arg| arg == "--no-webui").unwrap();
            let rest = &argv[fixed + 1..];
            rest.strip_prefix(&["--fit".to_owned(), "on".to_owned()][..])
                .unwrap_or(rest)
                .to_vec()
        })
        .collect()
}

#[test]
fn s11_3_s11_6_s11_13_fit_is_given_only_when_the_help_lists_it() {
    // A build whose help lists neither `--fit` nor flash attention: no
    // `--fit on`; layers chosen by hand give only their count.
    let help =
        "--metrics                               enable prometheus compatible metrics endpoint\n";
    let setup = setup(
        "fit_not_in_the_help",
        &with_help(help),
        &[("auto", ""), ("by-hand", "gpu_layers = 5\n")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["auto", "by-hand"]);
    for run in runs(&setup) {
        assert!(!run.args.argv.contains(&"--fit".to_owned()), "{run:?}");
    }
    assert_eq!(
        build_options(&setup),
        [vec!["--metrics"], vec!["--n-gpu-layers", "5", "--metrics"]]
    );
    finish(setup, gateway);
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

#[test]
fn s11_8_s11_2_the_memory_formats_are_given_after_flash_attention() {
    // The first-run model's 8-bit conversation memory (PLAN.md, the owner's
    // decision of 2026-11-19), written with spaces and capitals; a format
    // llama.cpp does not know is accepted but not passed (S-11.2).
    let setup = setup(
        "memory_formats_with_flash_attention",
        &Control::default(),
        &[
            ("q8", "cache_type_k = \" Q8_0 \"\ncache_type_v = \"q8_0\"\n"),
            (
                "mixed",
                "cache_type_k = \"q4_0\"\ncache_type_v = \"q3_k\"\n",
            ),
        ],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["q8", "mixed"]);
    let slots = slots_dir(&setup.home)
        .display()
        .to_string()
        .replace('\\', "/");
    let defaults = [
        "--metrics",
        "--no-context-shift",
        "--slot-save-path",
        &slots,
    ];
    let with = |formats: &[&str]| -> Vec<String> {
        ["--flash-attn", "on"]
            .iter()
            .chain(formats)
            .chain(&defaults)
            .map(|arg| (*arg).to_owned())
            .collect()
    };
    assert_eq!(
        build_options(&setup),
        [
            with(&["--cache-type-k", "q8_0", "--cache-type-v", "q8_0"]),
            with(&["--cache-type-k", "q4_0"]),
        ]
    );
    finish(setup, gateway);
}

#[test]
fn s11_8_without_flash_attention_a_quantized_value_format_is_given_as_f16() {
    // A build whose help lists the memory format options but not flash
    // attention: llama.cpp keeps values unquantized without it, so a
    // quantized value format is given as `f16`; key formats and the
    // unquantized `bf16` and `f32` are given as written.
    let help = "\
-ctk,  --cache-type-k TYPE              KV cache data type for K
-ctv,  --cache-type-v TYPE              KV cache data type for V
--metrics                               enable prometheus compatible metrics endpoint
";
    let setup = setup(
        "memory_formats_without_flash_attention",
        &with_help(help),
        &[
            ("q8", "cache_type_k = \"q8_0\"\ncache_type_v = \"q8_0\"\n"),
            (
                "bf16",
                "cache_type_k = \"iq4_nl\"\ncache_type_v = \"BF16\"\n",
            ),
            ("f32", "cache_type_v = \"f32\"\n"),
        ],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["q8", "bf16", "f32"]);
    assert_eq!(
        build_options(&setup),
        [
            vec![
                "--cache-type-k",
                "q8_0",
                "--cache-type-v",
                "f16",
                "--metrics"
            ],
            vec![
                "--cache-type-k",
                "iq4_nl",
                "--cache-type-v",
                "bf16",
                "--metrics"
            ],
            vec!["--cache-type-v", "f32", "--metrics"],
        ]
    );
    finish(setup, gateway);
}

#[test]
fn s11_2_a_memory_format_that_is_not_text_stops_the_start() {
    let setup = setup(
        "memory_format_not_text",
        &Control::default(),
        &[("m", "cache_type_k = 8\ncache_type_v = true\n")],
        "",
    );
    let finished = gateway_conformance::GatewayCommand::new(&setup.home)
        .env("RUNVIL_LLAMA_SERVER", &setup.program)
        .run(std::time::Duration::from_secs(30))
        .unwrap();
    assert!(!finished.status.success());
    for key in ["cache_type_k", "cache_type_v"] {
        let problem = format!("local_model \"m\": `{key}` must be a string");
        assert!(finished.stdout.contains(&problem), "{}", finished.stdout);
    }
    assert!(runs(&setup).is_empty());
    setup.home.remove().unwrap();
}

#[test]
fn s11_3_s11_8_s11_13_memory_formats_are_left_out_when_the_help_does_not_list_them() {
    // A build whose help lists flash attention but neither `-ctk`/
    // `--cache-type-k` nor `-ctv`/`--cache-type-v`: an option that depends on
    // the build is given only when the build has it (S-11.3); "as if the
    // build had them" is only for a help that cannot be read (S-11.13).
    let help = "\
-fa,   --flash-attn [on|off|auto]       set Flash Attention use
--metrics                               enable prometheus compatible metrics endpoint
";
    let setup = setup(
        "memory_formats_not_in_the_help",
        &with_help(help),
        &[("q8", "cache_type_k = \"q8_0\"\ncache_type_v = \"q8_0\"\n")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["q8"]);
    assert_eq!(build_options(&setup), [["--flash-attn", "on", "--metrics"]]);
    finish(setup, gateway);
}

#[test]
fn s11_8_s11_13_a_help_with_only_short_names_gives_them() {
    let help = "\
-ctk TYPE                               KV cache data type for K
-ctv TYPE                               KV cache data type for V
--metrics                               enable prometheus compatible metrics endpoint
";
    let setup = setup(
        "memory_formats_short_names",
        &with_help(help),
        &[("q8", "cache_type_k = \"q8_0\"\ncache_type_v = \"f16\"\n")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["q8"]);
    assert_eq!(
        build_options(&setup),
        [["-ctk", "q8_0", "-ctv", "f16", "--metrics"]]
    );
    finish(setup, gateway);
}
