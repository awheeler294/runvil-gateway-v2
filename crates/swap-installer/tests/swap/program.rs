//! The program itself, from its command line: a copy of the test build with
//! a stand-in Gateway added to its end, run on a stand-in install.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use swap_installer::find::{BACKUP, GATEWAY};
use swap_installer::payload;

use crate::support::{Stage, WORKSHOPS, ours, workshop_install};

/// Runs a copy of the program carrying `gateway`, with `args`, its
/// `LOCALAPPDATA` and Program Files in the stage and the registry stand-in
/// set to `registry`.
fn run_program(stage: &Stage, gateway: &[u8], args: &[&str], registry: Option<&Path>) -> Output {
    let program = fs::read(env!("CARGO_BIN_EXE_swap-installer")).unwrap();
    let copy = stage.root().join("Swap-In-New-Gateway.exe");
    fs::write(&copy, payload::append(&program, gateway)).unwrap();
    let program_files = stage.root().join("Program Files");
    let mut command = Command::new(&copy);
    command
        .args(args)
        .env("LOCALAPPDATA", stage.root().join("local"))
        .env("ProgramFiles", &program_files)
        .env("ProgramFiles(x86)", &program_files)
        .env("ProgramW6432", &program_files)
        .env_remove("RUNVIL_SWAP_TEST_REGISTRY");
    if let Some(folder) = registry {
        command.env("RUNVIL_SWAP_TEST_REGISTRY", folder);
    }
    let output = command.output().unwrap();
    fs::remove_file(copy).unwrap();
    output
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn the_program_swaps_with_yes() {
    let stage = Stage::new("program_yes");
    workshop_install(&stage);
    let output = run_program(&stage, &ours("build 1"), &["--yes"], None);
    assert!(output.status.success(), "{}", said(&output));
    assert!(said(&output).starts_with("Done."), "{}", said(&output));
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    assert_eq!(stage.read(BACKUP), WORKSHOPS);
}

#[test]
fn the_program_without_yes_asks_and_changes_nothing() {
    let stage = Stage::new("program_asks");
    workshop_install(&stage);
    let before = stage.snapshot();
    let output = run_program(&stage, &ours("build 1"), &[], None);
    assert!(!output.status.success());
    assert!(
        said(&output).starts_with("Put the new Runvil Gateway"),
        "{}",
        said(&output)
    );
    assert!(said(&output).contains("--yes"), "{}", said(&output));
    assert_eq!(stage.snapshot(), before);
}

#[test]
fn the_program_takes_a_folder_dragged_onto_it() {
    let stage = Stage::new("program_dragged");
    let dragged = stage.other_install("Somewhere Else");
    let output = run_program(
        &stage,
        &ours("build 1"),
        &[dragged.to_str().unwrap(), "--yes"],
        None,
    );
    assert!(output.status.success(), "{}", said(&output));
    assert_eq!(fs::read(dragged.join(GATEWAY)).unwrap(), ours("build 1"));
}

#[test]
fn the_program_reads_the_registry_stand_in() {
    let stage = Stage::new("program_registry");
    let recorded = stage.other_install("Chosen Folder");
    let output = run_program(&stage, &ours("build 1"), &["--yes"], Some(&recorded));
    assert!(output.status.success(), "{}", said(&output));
    assert_eq!(fs::read(recorded.join(GATEWAY)).unwrap(), ours("build 1"));
}

#[test]
fn the_program_refuses_an_unknown_option() {
    let stage = Stage::new("program_usage");
    workshop_install(&stage);
    let before = stage.snapshot();
    let output = run_program(&stage, &ours("build 1"), &["--force"], None);
    assert_eq!(output.status.code(), Some(2));
    assert!(said(&output).contains("usage:"), "{}", said(&output));
    assert_eq!(stage.snapshot(), before);
}

#[test]
fn the_program_pointed_at_the_real_runvil_folder_fails_outright() {
    let stage = Stage::new("program_real");
    let Some(real) = dirs::data_local_dir() else {
        return;
    };
    // A damaged installer and no --yes too, so even a broken safeguard
    // would change nothing.
    let real_runvil = real.join("Runvil");
    let output = run_program(&stage, b"no mark", &[real_runvil.to_str().unwrap()], None);
    assert!(!output.status.success());
    assert!(
        said(&output).starts_with("test safeguard"),
        "{}",
        said(&output)
    );
}

#[test]
fn the_program_with_the_real_local_app_data_fails_outright() {
    let stage = Stage::new("program_real_env");
    let Some(real) = dirs::data_local_dir() else {
        return;
    };
    let program = fs::read(env!("CARGO_BIN_EXE_swap-installer")).unwrap();
    let copy = stage.root().join("Swap-In-New-Gateway.exe");
    fs::write(&copy, payload::append(&program, b"no mark")).unwrap();
    let output = Command::new(&copy)
        .env("LOCALAPPDATA", &real)
        .env_remove("RUNVIL_SWAP_TEST_REGISTRY")
        .output()
        .unwrap();
    fs::remove_file(copy).unwrap();
    assert!(!output.status.success());
    assert!(
        said(&output).starts_with("test safeguard"),
        "{}",
        said(&output)
    );
}

#[test]
fn the_command_line_takes_yes_and_one_folder() {
    use std::ffi::OsString;
    use swap_installer::cli::{self, Args};
    let parse = |args: &[&str]| cli::parse(args.iter().map(OsString::from));
    assert_eq!(parse(&[]), Ok(Args::default()));
    assert_eq!(
        parse(&["--yes", r"C:\Runvil"]),
        Ok(Args {
            folder: Some(r"C:\Runvil".into()),
            yes: true
        })
    );
    assert!(parse(&["one", "two"]).is_err());
    assert!(parse(&["-y"]).is_err());
}
