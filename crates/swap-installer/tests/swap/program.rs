//! The program itself, from its command line: a copy of the test build with
//! a stand-in Gateway added to its end, run on a stand-in install. Test
//! builds never open a window: their message boxes are a stand-in that
//! prints each box and takes its answers from `RUNVIL_SWAP_TEST_ANSWERS`.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use crate::support::{Stage, WORKSHOPS, append, ours, workshop_install};
use swap_installer::find::{BACKUP, GATEWAY};

/// The stand-in boxes' answers.
const ANSWERS: &str = "RUNVIL_SWAP_TEST_ANSWERS";

/// Runs a copy of the program carrying `gateway`, with `args`, its
/// `LOCALAPPDATA`, user folder and Program Files in the stage and the
/// registry stand-in set to `registry`.
fn run_program(stage: &Stage, gateway: &[u8], args: &[&str], registry: Option<&Path>) -> Output {
    run_answering(stage, gateway, args, registry, None)
}

/// [`run_program`], the stand-in boxes answering `answers` (for example
/// `"yes,no"`).
fn run_answering(
    stage: &Stage,
    gateway: &[u8],
    args: &[&str],
    registry: Option<&Path>,
    answers: Option<&str>,
) -> Output {
    let program = fs::read(env!("CARGO_BIN_EXE_swap-installer")).unwrap();
    let copy = stage.root().join("Swap-In-New-Gateway.exe");
    fs::write(&copy, append(&program, gateway)).unwrap();
    let program_files = stage.root().join("Program Files");
    let mut command = Command::new(&copy);
    command
        .args(args)
        .env("LOCALAPPDATA", stage.root().join("local"))
        .env("ProgramFiles", &program_files)
        .env("ProgramFiles(x86)", &program_files)
        .env("ProgramW6432", &program_files)
        .env("USERPROFILE", stage.home())
        .env_remove("RUNVIL_SWAP_TEST_REGISTRY")
        .env_remove(ANSWERS);
    if let Some(folder) = registry {
        command.env("RUNVIL_SWAP_TEST_REGISTRY", folder);
    }
    if let Some(answers) = answers {
        command.env(ANSWERS, answers);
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
    assert!(
        said(&output).contains(
            "

Done."
        ),
        "{}",
        said(&output)
    );
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    assert_eq!(stage.read(BACKUP), WORKSHOPS);
}

#[test]
fn the_program_without_yes_asks_in_a_box_and_changes_nothing() {
    // No answers given: the stand-in box is answered "No".
    let stage = Stage::new("program_asks");
    workshop_install(&stage);
    let before = stage.snapshot();
    let output = run_program(&stage, &ours("build 1"), &[], None);
    assert!(!output.status.success());
    assert!(
        said(&output).starts_with(
            "[Yes/No] In use now: Workshop's own Gateway.

Put the new Runvil"
        ),
        "{}",
        said(&output)
    );
    // A "No" gets no further box.
    assert!(!said(&output).contains("[OK]"), "{}", said(&output));
    assert_eq!(stage.snapshot(), before);
}

#[test]
fn the_program_answered_yes_in_its_boxes_swaps_and_says_done() {
    let stage = Stage::new("program_boxes_yes");
    workshop_install(&stage);
    let output = run_answering(&stage, &ours("build 1"), &[], None, Some("yes"));
    assert!(output.status.success(), "{}", said(&output));
    assert!(
        said(&output).contains("[OK] In use now: the new Runvil Gateway")
            && said(&output).contains(
                "

Done. Start Workshop as usual"
            ),
        "{}",
        said(&output)
    );
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
}

#[test]
fn the_program_switches_back_when_run_again() {
    let stage = Stage::new("program_switch_back");
    workshop_install(&stage);
    let output = run_program(&stage, &ours("build 1"), &["--yes"], None);
    assert!(output.status.success(), "{}", said(&output));
    let output = run_answering(&stage, &ours("build 1"), &[], None, Some("yes"));
    assert!(output.status.success(), "{}", said(&output));
    assert!(
        said(&output).starts_with("[Yes/No] In use now: the new Runvil Gateway"),
        "{}",
        said(&output)
    );
    assert!(
        said(&output).contains(
            "[OK] In use now: Workshop's own Gateway.

Done. Workshop's own Gateway is back"
        ),
        "{}",
        said(&output)
    );
    assert_eq!(stage.read(GATEWAY), WORKSHOPS);
    assert!(!stage.file(BACKUP).exists());
}

#[test]
fn the_program_with_yes_makes_no_copy_of_runvil() {
    let stage = Stage::new("program_yes_no_copy");
    workshop_install(&stage);
    fs::create_dir_all(stage.dot_runvil()).unwrap();
    fs::write(stage.dot_runvil().join("gateway.toml"), "x").unwrap();
    let output = run_program(&stage, &ours("build 1"), &["--yes"], None);
    assert!(output.status.success(), "{}", said(&output));
    assert!(
        !said(&output).contains(".runvil-backup"),
        "{}",
        said(&output)
    );
    let names: Vec<_> = fs::read_dir(stage.home())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, [".runvil"]);
}

#[test]
fn the_program_with_yes_never_switches_back() {
    let stage = Stage::new("program_yes_keeps");
    workshop_install(&stage);
    run_program(&stage, &ours("build 1"), &["--yes"], None);
    let output = run_program(&stage, &ours("build 1"), &["--yes"], None);
    assert!(output.status.success(), "{}", said(&output));
    assert!(said(&output).contains("already in"), "{}", said(&output));
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    assert_eq!(stage.read(BACKUP), WORKSHOPS);
}

#[test]
fn the_program_takes_a_folder_dragged_onto_it_and_asks() {
    let stage = Stage::new("program_dragged_asks");
    let dragged = stage.other_install("Somewhere Else");
    let output = run_answering(
        &stage,
        &ours("build 1"),
        &[dragged.to_str().unwrap()],
        None,
        Some("yes"),
    );
    assert!(output.status.success(), "{}", said(&output));
    assert!(
        said(&output).contains(&dragged.display().to_string()),
        "{}",
        said(&output)
    );
    assert_eq!(fs::read(dragged.join(GATEWAY)).unwrap(), ours("build 1"));
}

#[test]
fn the_program_with_the_real_user_folder_fails_outright() {
    let stage = Stage::new("program_real_home");
    let Some(home) = dirs::home_dir() else {
        return;
    };
    workshop_install(&stage);
    let program = fs::read(env!("CARGO_BIN_EXE_swap-installer")).unwrap();
    let copy = stage.root().join("Swap-In-New-Gateway.exe");
    // A damaged installer, so even a broken safeguard changes nothing.
    fs::write(&copy, append(&program, b"no mark")).unwrap();
    let output = Command::new(&copy)
        .env("LOCALAPPDATA", stage.root().join("local"))
        .env("USERPROFILE", &home)
        .env_remove("RUNVIL_SWAP_TEST_REGISTRY")
        .env_remove(ANSWERS)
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
    fs::write(&copy, append(&program, b"no mark")).unwrap();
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

#[test]
fn the_program_run_from_the_kept_switcher_works_on_its_own_folder() {
    let stage = Stage::new("program_from_switcher");
    workshop_install(&stage);
    let output = run_program(&stage, &ours("build 1"), &["--yes"], None);
    assert!(output.status.success(), "{}", said(&output));
    // The kept switcher is a working copy of the program: run from the
    // Runvil folder, with Runvil nowhere else, it finds that folder.
    let kept = stage.file(swap_installer::find::SWITCHER);
    let program_files = stage.root().join("Program Files");
    let output = Command::new(&kept)
        .env("LOCALAPPDATA", stage.root().join("nowhere"))
        .env("ProgramFiles", &program_files)
        .env("ProgramFiles(x86)", &program_files)
        .env("ProgramW6432", &program_files)
        .env("USERPROFILE", stage.home())
        .env_remove("RUNVIL_SWAP_TEST_REGISTRY")
        .env("RUNVIL_SWAP_TEST_ANSWERS", "yes")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", said(&output));
    assert!(
        said(&output).starts_with("[Yes/No] In use now: the new Runvil Gateway"),
        "{}",
        said(&output)
    );
    assert_eq!(stage.read(GATEWAY), WORKSHOPS);
}
