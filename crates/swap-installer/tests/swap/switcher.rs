//! The kept switcher and "In use now" (decision 634): whenever the new
//! Gateway is put in, the program keeps a copy of its own file as
//! `Switch-Runvil-Gateway.exe` in the Runvil folder, so the person can switch
//! to the new Gateway or back to Workshop's own at any time; every box says
//! which Gateway is in the folder now. Stand-in folders only.

use std::fs;
use std::path::Path;

use swap_installer::ask::{Answer, Question, Topic};
use swap_installer::find::{self, BACKUP, Environment, Found, GATEWAY, SWITCHER, WORKSHOP};
use swap_installer::{Outcome, Report};

use crate::support::{Stage, WORKSHOPS, append, ours, workshop_install};

/// What the installer file `Swap.exe` holds, as bytes.
fn installer_bytes(stage: &Stage) -> Vec<u8> {
    fs::read(stage.root().join("Swap.exe")).unwrap()
}

/// Runs the installer file `installer` as the program does, answering in
/// order, with `environment`.
fn run_from(
    installer: &Path,
    environment: &Environment,
    answers: &[Answer],
) -> (Report, Vec<Question>) {
    let mut asked = Vec::new();
    let mut answers = answers.iter().copied();
    let report = swap_installer::run_reporting(installer, environment, &mut |question| {
        asked.push(question.clone());
        answers
            .next()
            .unwrap_or_else(|| question.buttons().declined())
    });
    (report, asked)
}

/// The stand-in install after a first swap of `build`, and its report.
fn swapped(test: &str, build: &str) -> (Stage, Report) {
    let stage = Stage::new(test);
    workshop_install(&stage);
    let installer = stage.installer(&ours(build));
    let (report, _) = run_from(&installer, &stage.environment(), &[Answer::Yes]);
    assert!(matches!(report.outcome, Outcome::Done { .. }), "{report:?}");
    (stage, report)
}

/// An installer file of another build, which this program recognises.
fn other_build_installer() -> Vec<u8> {
    append(b"an older installer program", &ours("build 0"))
}

#[test]
fn the_switcher_is_kept_on_the_first_swap() {
    let (stage, report) = swapped("switcher_first", "build 1");
    assert_eq!(stage.read(SWITCHER), installer_bytes(&stage));
    assert_eq!(stage.names(), [SWITCHER, GATEWAY, BACKUP, WORKSHOP]);
    let message = report.message();
    assert!(
        message.contains(&format!(
            "To switch back or forth at any time, open {SWITCHER} in {}.",
            stage.install().display()
        )),
        "{message}"
    );
}

#[test]
fn the_switcher_is_left_alone_when_it_is_this_same_build() {
    let stage = Stage::new("switcher_same");
    workshop_install(&stage);
    let installer = stage.installer(&ours("build 1"));
    fs::copy(&installer, stage.file(SWITCHER)).unwrap();
    let (report, _) = run_from(&installer, &stage.environment(), &[Answer::Yes]);
    assert!(matches!(report.outcome, Outcome::Done { .. }), "{report:?}");
    assert_eq!(stage.read(SWITCHER), installer_bytes(&stage));
    assert_eq!(stage.names(), [SWITCHER, GATEWAY, BACKUP, WORKSHOP]);
    assert!(report.message().contains(&format!("open {SWITCHER} in")));
}

#[test]
fn the_switcher_of_another_build_is_replaced() {
    let stage = Stage::new("switcher_other_build");
    workshop_install(&stage);
    stage.put(SWITCHER, &other_build_installer());
    let (report, _) = run_from(
        &stage.installer(&ours("build 1")),
        &stage.environment(),
        &[Answer::Yes],
    );
    assert!(matches!(report.outcome, Outcome::Done { .. }), "{report:?}");
    assert_eq!(stage.read(SWITCHER), installer_bytes(&stage));
    // Nothing is left over: the older switcher is gone, no half-written one.
    assert_eq!(stage.names(), [SWITCHER, GATEWAY, BACKUP, WORKSHOP]);
}

#[test]
fn an_unrecognised_file_of_that_name_is_never_touched() {
    let stage = Stage::new("switcher_unrecognised");
    workshop_install(&stage);
    stage.put(SWITCHER, b"the person's own file");
    let (report, _) = run_from(
        &stage.installer(&ours("build 1")),
        &stage.environment(),
        &[Answer::Yes],
    );
    // The swap still counts as done.
    assert!(matches!(report.outcome, Outcome::Done { .. }), "{report:?}");
    assert!(report.succeeded());
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    assert_eq!(stage.read(SWITCHER), b"the person's own file");
    assert_eq!(stage.names(), [SWITCHER, GATEWAY, BACKUP, WORKSHOP]);
    let message = report.message();
    assert!(
        message.contains(&format!("{SWITCHER} was already there")),
        "{message}"
    );
    assert!(message.contains("left alone"), "{message}");
}

#[test]
fn a_switcher_that_cannot_be_kept_does_not_undo_the_swap() {
    let stage = Stage::new("switcher_cannot_be_kept");
    workshop_install(&stage);
    // A folder where the half-written copy goes.
    fs::create_dir(stage.file(&format!("{SWITCHER}.new"))).unwrap();
    let (report, _) = run_from(
        &stage.installer(&ours("build 1")),
        &stage.environment(),
        &[Answer::Yes],
    );
    assert!(matches!(report.outcome, Outcome::Done { .. }), "{report:?}");
    assert!(report.succeeded());
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    assert!(!stage.file(SWITCHER).exists());
    let message = report.message();
    assert!(
        message.contains(&format!("{SWITCHER} could not be kept")),
        "{message}"
    );
    assert!(message.contains("in the way"), "{message}");
}

#[test]
fn switching_back_keeps_the_switcher() {
    let (stage, _) = swapped("switcher_kept_on_back", "build 1");
    let installer = stage.root().join("Swap.exe");
    let (report, _) = run_from(&installer, &stage.environment(), &[Answer::Yes]);
    assert!(
        matches!(report.outcome, Outcome::SwitchedBack { .. }),
        "{report:?}"
    );
    assert_eq!(stage.read(GATEWAY), WORKSHOPS);
    assert_eq!(stage.read(SWITCHER), installer_bytes(&stage));
    assert_eq!(stage.names(), [SWITCHER, GATEWAY, WORKSHOP]);
    let message = report.message();
    assert!(
        message.contains(&format!(
            "To use the new Gateway again, open {SWITCHER} in {}.",
            stage.install().display()
        )),
        "{message}"
    );
}

#[test]
fn switching_back_without_a_kept_switcher_names_none() {
    let (stage, _) = swapped("switcher_not_there", "build 1");
    fs::remove_file(stage.file(SWITCHER)).unwrap();
    let installer = stage.root().join("Swap.exe");
    let (report, _) = run_from(&installer, &stage.environment(), &[Answer::Yes]);
    assert!(
        matches!(report.outcome, Outcome::SwitchedBack { .. }),
        "{report:?}"
    );
    assert!(!report.message().contains(SWITCHER), "{}", report.message());
}

#[test]
fn running_from_the_kept_switcher_finds_its_own_folder() {
    let stage = Stage::new("switcher_own_folder");
    let own = stage.other_install("elsewhere");
    let environment = Environment {
        program_folder: Some(own.clone()),
        ..Environment::default()
    };
    assert_eq!(find::find(&environment), Found::At(own));
    // A folder with no Workshop in it is not Runvil, so it is passed over.
    let not_runvil = stage.root().join("downloads");
    fs::create_dir(&not_runvil).unwrap();
    let environment = Environment {
        program_folder: Some(not_runvil),
        local_app_data: Some(stage.root().join("local")),
        ..Environment::default()
    };
    assert_eq!(find::find(&environment), Found::At(stage.install()));
}

#[test]
fn a_dragged_folder_comes_first_then_the_programs_own_then_the_registry() {
    let stage = Stage::new("switcher_search_order");
    let dragged = stage.other_install("dragged");
    let own = stage.other_install("own");
    let registry = stage.other_install("registry");
    let mut environment = Environment {
        given: Some(dragged.clone()),
        program_folder: Some(own.clone()),
        registry: Some(registry.clone()),
        local_app_data: Some(stage.root().join("local")),
        ..Environment::default()
    };
    assert_eq!(find::find(&environment), Found::At(dragged));
    environment.given = None;
    assert_eq!(find::find(&environment), Found::At(own));
    environment.program_folder = None;
    assert_eq!(find::find(&environment), Found::At(registry));
    environment.registry = None;
    assert_eq!(find::find(&environment), Found::At(stage.install()));
}

#[test]
fn new_then_workshops_then_new_again_using_only_the_kept_switcher() {
    let (stage, _) = swapped("switcher_round_trip", "build 1");
    // The downloaded file is gone: only the kept switcher is left, and it
    // finds its own folder.
    fs::remove_file(stage.root().join("Swap.exe")).unwrap();
    let kept = stage.file(SWITCHER);
    let environment = Environment {
        program_folder: Some(stage.install()),
        program_files: vec![stage.root().join("Program Files")],
        dot_runvil: Some(stage.dot_runvil()),
        ..Environment::default()
    };
    let (report, _) = run_from(&kept, &environment, &[Answer::Yes]);
    assert!(
        matches!(report.outcome, Outcome::SwitchedBack { .. }),
        "{report:?}"
    );
    assert_eq!(stage.read(GATEWAY), WORKSHOPS);
    let (report, asked) = run_from(&kept, &environment, &[Answer::Yes, Answer::No]);
    assert!(matches!(report.outcome, Outcome::Done { .. }), "{report:?}");
    assert_eq!(asked[0].topic, Topic::PutIn);
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    assert_eq!(stage.read(BACKUP), WORKSHOPS);
    // Running from it, the switcher is left alone, and still named.
    assert_eq!(stage.names(), [SWITCHER, GATEWAY, BACKUP, WORKSHOP]);
    assert!(report.message().contains(&format!("open {SWITCHER} in")));
}

/// The first line of `text`.
fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

const BUILD: &str = "0.4.0-dev (built 27 November 2026)";

#[test]
fn in_use_now_names_the_new_gateway_in_every_question_and_result() {
    let (stage, _) = swapped("in_use_new", "build 1");
    let installer = stage.root().join("Swap.exe");
    let line = format!("In use now: the new Runvil Gateway {BUILD}.");
    // Asked while the new Gateway is in; said No: nothing changed.
    let (report, asked) = run_from(&installer, &stage.environment(), &[Answer::No]);
    assert_eq!(first_line(&asked[0].text), line);
    assert_eq!(first_line(&report.message()), line);
}

#[test]
fn in_use_now_names_another_build_of_the_new_gateway() {
    let (stage, _) = swapped("in_use_other_build", "build 1");
    let installer = stage.installer(&ours("build 2"));
    // Update (Yes): before, another build; after, this build.
    let (report, asked) = run_from(&installer, &stage.environment(), &[Answer::Yes]);
    assert_eq!(
        first_line(&asked[0].text),
        "In use now: another build of the new Runvil Gateway."
    );
    assert_eq!(
        first_line(&report.message()),
        format!("In use now: the new Runvil Gateway {BUILD}.")
    );
}

#[test]
fn in_use_now_names_workshops_gateway_before_and_after() {
    let stage = Stage::new("in_use_workshops");
    workshop_install(&stage);
    let installer = stage.installer(&ours("build 1"));
    // Before: Workshop's own; said No, so it is still Workshop's own after.
    let (report, asked) = run_from(&installer, &stage.environment(), &[Answer::No]);
    let line = "In use now: Workshop's own Gateway.";
    assert_eq!(first_line(&asked[0].text), line);
    assert_eq!(first_line(&report.message()), line);
    // Said Yes: Workshop's own before, the new one after.
    let (report, asked) = run_from(&installer, &stage.environment(), &[Answer::Yes]);
    assert_eq!(first_line(&asked[0].text), line);
    assert_eq!(
        first_line(&report.message()),
        format!("In use now: the new Runvil Gateway {BUILD}.")
    );
    // Switched back: the new one before, Workshop's own after.
    let (report, asked) = run_from(&installer, &stage.environment(), &[Answer::Yes]);
    assert_eq!(
        first_line(&asked[0].text),
        format!("In use now: the new Runvil Gateway {BUILD}.")
    );
    assert_eq!(first_line(&report.message()), line);
}

#[test]
fn in_use_now_names_no_gateway_when_only_the_backup_is_there() {
    let stage = Stage::new("in_use_none");
    stage.put(BACKUP, WORKSHOPS);
    let installer = stage.installer(&ours("build 1"));
    let line = format!("In use now: no Gateway (Workshop's own is kept as {BACKUP}).");
    // Put the new one in (Yes): none before, the new one after.
    let (report, asked) = run_from(&installer, &stage.environment(), &[Answer::Yes]);
    assert_eq!(first_line(&asked[0].text), line);
    assert_eq!(
        first_line(&report.message()),
        format!("In use now: the new Runvil Gateway {BUILD}.")
    );
}

#[test]
fn results_with_no_runvil_or_a_damaged_file_have_no_in_use_line() {
    let stage = Stage::new("in_use_not_found");
    fs::remove_file(stage.file(WORKSHOP)).unwrap();
    let installer = stage.installer(&ours("build 1"));
    let (report, _) = run_from(&installer, &stage.environment(), &[]);
    assert_eq!(report.outcome, Outcome::NotFound);
    assert_eq!(report.message(), Outcome::NotFound.message());
    let damaged = stage.root().join("Damaged.exe");
    fs::write(&damaged, b"not an installer").unwrap();
    let (report, _) = run_from(&damaged, &stage.environment(), &[]);
    assert_eq!(report.outcome, Outcome::Damaged);
    assert_eq!(report.message(), Outcome::Damaged.message());
}

#[test]
fn the_question_before_a_swap_says_where_the_switcher_will_be() {
    let stage = Stage::new("question_names_switcher");
    workshop_install(&stage);
    let (_, asked) = stage.run_with(&ours("build 1"), &[]);
    assert!(
        asked[0].text.contains(SWITCHER) && !asked[0].text.contains("running this file again"),
        "{}",
        asked[0].text
    );
}

#[test]
fn switching_back_names_a_kept_switcher_of_another_build_truthfully() {
    let (stage, _) = swapped("switcher_other_on_back", "build 1");
    stage.put(SWITCHER, &other_build_installer());
    let installer = stage.root().join("Swap.exe");
    let (report, _) = run_from(&installer, &stage.environment(), &[Answer::Yes]);
    let message = report.message();
    assert!(
        message.contains(&format!(
            "To put a new Gateway in again, open {SWITCHER} in {} (it holds the build made on",
            stage.install().display()
        )),
        "{message}"
    );
    assert!(
        !message.contains("To use the new Gateway again"),
        "{message}"
    );
}
