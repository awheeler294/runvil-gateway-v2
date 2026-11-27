//! Finding Runvil (step 2): a folder given, the registry's folder (a
//! stand-in here), `%LOCALAPPDATA%\Runvil`; a Runvil install is a folder
//! holding `runvil-workshop.exe`; "not found", "not a Runvil folder" and
//! "needs administrator".

use std::fs;

use swap_installer::Outcome;
use swap_installer::find::{self, BACKUP, Found, GATEWAY, WORKSHOP};

use crate::support::{Stage, WORKSHOPS, ours};

#[test]
fn the_folders_are_tried_given_then_registry_then_local_app_data() {
    let stage = Stage::new("order");
    let mut environment = stage.environment();
    environment.given = Some(stage.root().join("given"));
    environment.registry = Some(stage.root().join("registry"));
    assert_eq!(
        environment.candidates(),
        vec![
            stage.root().join("given"),
            stage.root().join("registry"),
            stage.install(),
        ]
    );
}

#[test]
fn a_given_runvil_folder_comes_first() {
    let stage = Stage::new("given_first");
    stage.put(GATEWAY, WORKSHOPS);
    let given = stage.other_install("elsewhere");
    let mut environment = stage.environment();
    environment.given = Some(given.clone());
    assert_eq!(find::find(&environment), Found::At(given));
}

#[test]
fn the_registry_folder_comes_before_local_app_data() {
    let stage = Stage::new("registry_second");
    stage.put(GATEWAY, WORKSHOPS);
    let recorded = stage.other_install("chosen");
    let mut environment = stage.environment();
    environment.registry = Some(recorded.clone());
    assert_eq!(find::find(&environment), Found::At(recorded));
}

#[test]
fn a_registry_folder_with_only_a_stray_gateway_is_passed_over() {
    let stage = Stage::new("stray_gateway");
    stage.put(GATEWAY, WORKSHOPS);
    // A build folder, say: a runvil-gateway.exe but no Workshop.
    let stray = stage.root().join("target").join("release");
    fs::create_dir_all(&stray).unwrap();
    fs::write(stray.join(GATEWAY), WORKSHOPS).unwrap();
    let mut environment = stage.environment();
    environment.registry = Some(stray);
    assert_eq!(find::find(&environment), Found::At(stage.install()));
    environment.registry = Some(stage.root().join("missing"));
    assert_eq!(find::find(&environment), Found::At(stage.install()));
}

#[test]
fn a_dragged_folder_that_is_not_runvil_stops_with_a_clear_message() {
    let stage = Stage::new("dragged_not_runvil");
    stage.put(GATEWAY, WORKSHOPS);
    let stray = stage.root().join("dev");
    fs::create_dir(&stray).unwrap();
    fs::write(stray.join(GATEWAY), WORKSHOPS).unwrap();
    let mut environment = stage.environment();
    environment.given = Some(stray.clone());
    assert_eq!(find::find(&environment), Found::NotRunvil(stray.clone()));

    let before = stage.snapshot();
    let installer = stage.installer(&ours("build 1"));
    let outcome = swap_installer::run(&installer, &environment, &mut |_| true);
    assert_eq!(outcome, Outcome::NotRunvilFolder { folder: stray });
    assert!(
        outcome.message().contains(WORKSHOP),
        "{}",
        outcome.message()
    );
    assert!(outcome.message().ends_with("Nothing was changed."));
    assert_eq!(stage.snapshot(), before);
}

#[test]
fn a_runvil_folder_holding_only_the_kept_original_counts() {
    let stage = Stage::new("only_original");
    stage.put(BACKUP, WORKSHOPS);
    assert_eq!(find::find(&stage.environment()), Found::At(stage.install()));
}

#[test]
fn no_runvil_anywhere_is_not_found_and_changes_nothing() {
    let stage = Stage::new("not_found");
    // A Gateway alone is not a Runvil install.
    fs::remove_file(stage.file(WORKSHOP)).unwrap();
    stage.put(GATEWAY, WORKSHOPS);
    let before = stage.snapshot();
    let (outcome, asked) = stage.run(&ours("build 1"), true);
    assert_eq!(outcome, Outcome::NotFound);
    assert!(asked.is_empty());
    assert!(
        outcome
            .message()
            .contains("drag that folder onto this file")
    );
    assert_eq!(stage.snapshot(), before);
}

#[test]
fn a_folder_under_program_files_needs_administrator() {
    let stage = Stage::new("program_files");
    let protected = stage.other_install("Program Files/Runvil");
    let mut environment = stage.environment();
    // Written another way: case and a `.` do not hide it.
    environment.given = Some(stage.root().join("PROGRAM FILES").join(".").join("Runvil"));
    let found = find::find(&environment);
    assert!(matches!(found, Found::NeedsAdmin(_)), "{found:?}");

    environment.given = Some(protected.clone());
    let before = stage.snapshot();
    let installer = stage.installer(&ours("build 1"));
    let outcome = swap_installer::run(&installer, &environment, &mut |_| true);
    assert_eq!(outcome, Outcome::NeedsAdmin { folder: protected });
    assert!(outcome.message().contains("administrator"));
    assert_eq!(stage.snapshot(), before);
}
