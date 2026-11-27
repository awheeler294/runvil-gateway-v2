//! "Nothing running" (step 4, decision 500): a copy of this test program,
//! named `runvil-gateway.exe` or `runvil-workshop.exe` and running only
//! [`stand_in_waits`], stands in for a running Gateway or Workshop; each
//! test stops the copy it started, by its handle. The installer never stops
//! anything.

use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use swap_installer::Outcome;
use swap_installer::find::{BACKUP, GATEWAY, WORKSHOP};
use swap_installer::running::{self, Use};

use crate::support::{Stage, WORKSHOPS, ours, yes};

/// The stand-in's only test, by its full name.
const WAITS: &str = "running::stand_in_waits";

/// A running stand-in program, stopped by its handle when dropped.
pub(crate) struct StandIn(Child);

impl StandIn {
    pub(crate) fn start(exe: &Path) -> Self {
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::copy(std::env::current_exe().unwrap(), exe).unwrap();
        let child = Command::new(exe)
            .args([WAITS, "--exact", "--ignored"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Self(child)
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Only the stand-in runs this: it waits two minutes at most, until the
/// test that started it stops it.
#[test]
#[ignore = "run only by the running tests, as their stand-in program"]
fn stand_in_waits() {
    std::thread::sleep(Duration::from_secs(120));
}

#[test]
fn a_running_gateway_in_the_folder_stops_the_swap() {
    let stage = Stage::new("gateway_runs");
    let running = StandIn::start(&stage.file(GATEWAY));
    stage.put(BACKUP, WORKSHOPS);
    assert_eq!(running::check(&stage.file(GATEWAY)), Use::Running);
    let before = stage.snapshot();
    let (outcome, _) = stage.run(&ours("build 1"), true);
    assert_eq!(outcome, Outcome::StillRunning);
    assert!(outcome.message().contains("choose Quit"), "{outcome:?}");
    assert!(!outcome.message().contains("Task Manager"));
    assert_eq!(stage.snapshot(), before);
    drop(running);
}

#[test]
fn a_running_workshop_in_the_folder_stops_the_swap() {
    let stage = Stage::new("workshop_runs");
    stage.put(GATEWAY, WORKSHOPS);
    let running = StandIn::start(&stage.file(WORKSHOP));
    let before = stage.snapshot();
    let (outcome, _) = stage.run(&ours("build 1"), true);
    assert_eq!(outcome, Outcome::StillRunning);
    assert_eq!(stage.snapshot(), before);
    drop(running);
}

#[test]
fn a_program_started_while_waiting_is_caught_just_before_the_renames() {
    // The new Gateway is in place without a backup, so a second question
    // comes after the first "nothing running" check; Workshop starts while
    // it waits.
    let stage = Stage::new("started_late");
    stage.put(GATEWAY, &ours("build 1"));
    let installer = stage.installer(&ours("build 2"));
    let mut started = None;
    let mut asked = 0;
    let outcome = swap_installer::run(&installer, &stage.environment(), &mut |question| {
        asked += 1;
        if asked == 2 {
            started = Some(StandIn::start(&stage.file(WORKSHOP)));
        }
        yes(question)
    });
    assert_eq!(asked, 2);
    assert_eq!(outcome, Outcome::StillRunning);
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    assert_eq!(stage.names(), [GATEWAY, WORKSHOP]);
    drop(started);
}

#[test]
fn a_gateway_running_from_another_folder_does_not_stop_the_swap() {
    let stage = Stage::new("other_folder_runs");
    stage.put(GATEWAY, WORKSHOPS);
    let elsewhere = StandIn::start(&stage.root().join("target").join(GATEWAY));
    let (outcome, _) = stage.run(&ours("build 1"), true);
    assert_eq!(
        outcome,
        Outcome::Done {
            kept_older: None,
            runvil_copy: None
        }
    );
    assert_eq!(stage.read(GATEWAY), ours("build 1"));
    drop(elsewhere);
}

#[test]
fn a_missing_file_and_a_closed_one_are_free() {
    let stage = Stage::new("not_in_use");
    assert_eq!(running::check(&stage.file(GATEWAY)), Use::Free);
    stage.put(GATEWAY, WORKSHOPS);
    assert_eq!(running::check(&stage.file(GATEWAY)), Use::Free);
    assert_eq!(running::check_folder(&stage.install()), Use::Free);
}

#[test]
fn a_file_that_cannot_be_checked_is_never_free() {
    let stage = Stage::new("cannot_check");
    // A folder by the Gateway's name cannot be opened as a file.
    fs::create_dir(stage.file(GATEWAY)).unwrap();
    let found = running::check(&stage.file(GATEWAY));
    assert!(matches!(found, Use::CannotCheck { .. }), "{found:?}");
}

#[test]
fn a_read_only_gateway_says_why_and_changes_nothing() {
    let stage = Stage::new("read_only");
    stage.put(GATEWAY, WORKSHOPS);
    let gateway = stage.file(GATEWAY);
    let mut permissions = fs::metadata(&gateway).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&gateway, permissions.clone()).unwrap();
    let before = stage.snapshot();
    let (outcome, _) = stage.run(&ours("build 1"), true);
    let after = stage.snapshot();
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "the test gives back the file it made read-only, so it can be removed"
    )]
    permissions.set_readonly(false);
    fs::set_permissions(&gateway, permissions).unwrap();
    let Outcome::CannotCheck { file, .. } = &outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(file, &gateway);
    assert!(
        outcome.message().contains("read-only"),
        "{}",
        outcome.message()
    );
    assert!(outcome.message().ends_with("Nothing was changed."));
    assert_eq!(after, before);
}
