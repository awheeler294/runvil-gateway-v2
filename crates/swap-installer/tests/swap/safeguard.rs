//! The test safeguard: a test build pointed at the real
//! `%LOCALAPPDATA%\Runvil` (as Windows reports it, whatever `LOCALAPPDATA`
//! says), or anywhere outside the temporary folder, fails outright before
//! anything is looked at. Each refused run also carries a damaged
//! installer and answers no, so even a broken safeguard changes nothing.

use std::path::PathBuf;

use swap_installer::safeguard::{self, MESSAGE_START, System};
use swap_installer::{Environment, Outcome};

use crate::support::{Stage, declined};

fn system(stage: &Stage) -> System {
    System {
        temp_dir: std::env::temp_dir(),
        real_local_app_data: Some(stage.root().join("real-local")),
        real_home: Some(stage.root().join("real-home")),
    }
}

#[test]
fn places_inside_the_temporary_folder_pass() {
    let stage = Stage::new("inside_passes");
    let places = [stage.install(), stage.root().join("given")];
    assert_eq!(safeguard::check(&places, &system(&stage)), Ok(()));
}

#[test]
fn the_real_runvil_folder_is_refused() {
    let stage = Stage::new("real_refused");
    let real = stage.root().join("real-local").join("Runvil");
    let refused = safeguard::check(&[real.join("sub").join("..")], &system(&stage)).unwrap_err();
    assert!(refused.starts_with(MESSAGE_START), "{refused}");
    assert!(refused.contains("real"), "{refused}");
    let upper = PathBuf::from(real.display().to_string().to_uppercase());
    assert!(safeguard::check(&[upper], &system(&stage)).is_err());
}

#[test]
fn the_real_dot_runvil_folder_is_refused() {
    let stage = Stage::new("real_dot_runvil_refused");
    let real = stage.root().join("real-home").join(".runvil");
    let refused = safeguard::check(&[real], &system(&stage)).unwrap_err();
    assert!(refused.starts_with(MESSAGE_START), "{refused}");
    assert!(refused.contains("real"), "{refused}");
    // The user folder holding it is refused too.
    assert!(safeguard::check(&[stage.root().join("real-home")], &system(&stage)).is_err());
}

#[test]
fn every_place_it_could_use_is_judged() {
    let stage = Stage::new("places");
    let environment = stage.environment();
    let places = environment.places();
    assert!(places.contains(&stage.install()), "{places:?}");
    assert!(places.contains(&stage.dot_runvil()), "{places:?}");
}

#[test]
fn a_place_outside_the_temporary_folder_is_refused() {
    let stage = Stage::new("outside_refused");
    let outside = std::env::temp_dir().join("..").join("rgw-swap-outside");
    let refused = safeguard::check(&[stage.install(), outside], &system(&stage)).unwrap_err();
    assert!(refused.starts_with(MESSAGE_START), "{refused}");
    assert_eq!(refused.lines().count(), 1, "{refused}");
}

#[test]
fn a_run_pointed_at_the_real_local_app_data_fails_outright() {
    let stage = Stage::new("run_real");
    let Some(real) = dirs::data_local_dir() else {
        return;
    };
    let installer = stage.root().join("Swap.exe");
    std::fs::write(&installer, b"a damaged installer").unwrap();
    for environment in [
        Environment {
            local_app_data: Some(real.clone()),
            ..Environment::default()
        },
        Environment {
            given: Some(real.join("Runvil")),
            ..stage.environment()
        },
        Environment {
            registry: Some(real.join("Runvil")),
            ..stage.environment()
        },
        Environment {
            program_folder: Some(real.join("Runvil")),
            ..stage.environment()
        },
    ] {
        refused(&installer, &environment);
    }
}

#[test]
fn a_run_pointed_at_the_real_dot_runvil_fails_outright() {
    let stage = Stage::new("run_real_dot_runvil");
    let Some(home) = dirs::home_dir() else {
        return;
    };
    let installer = stage.root().join("Swap.exe");
    std::fs::write(&installer, b"a damaged installer").unwrap();
    let environment = Environment {
        dot_runvil: Some(home.join(".runvil")),
        ..stage.environment()
    };
    refused(&installer, &environment);
}

fn refused(installer: &std::path::Path, environment: &Environment) {
    let outcome = swap_installer::run(installer, environment, &mut declined);
    let Outcome::Refused { reason } = &outcome else {
        panic!("{outcome:?}");
    };
    assert!(reason.starts_with(MESSAGE_START), "{reason}");
}
