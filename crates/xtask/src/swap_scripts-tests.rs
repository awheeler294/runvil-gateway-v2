//! The swap files on stand-in folders (`SWAP_TEST_INSTALL`,
//! `SWAP_TEST_HOME`). A copy of this test program named
//! `runvil-gateway.exe`, running only [`stand_in_waits`], stands in for a
//! running Gateway; each test stops the copy it started, by its handle.

#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::fixture::Fixture;

const SWAP: &str = "SWAP-IN-NEW-GATEWAY.cmd";
const SWITCH_BACK: &str = "SWITCH-BACK-GATEWAY.cmd";
const EXE: &str = "runvil-gateway.exe";
const KEPT: &str = "runvil-gateway.exe.original";
/// A stand-in new Gateway: it carries the new Gateway's mark text.
const NEW: &str = "new runvil-gateway-v2 swap mark 5f0c9e2a-8b14-4d6e-a3c7-91d2e6b04f38";
/// What the old files told the owner, which led to ending test Gateways.
const OLD_ADVICE: &str = "Task Manager shows no runvil-gateway.exe";
/// The stand-in's only test, by its full name.
const WAITS: &str = "swap_scripts::tests::stand_in_waits";

/// A running stand-in Gateway, stopped by its handle when dropped.
struct StandIn(Child);

impl StandIn {
    /// Copies this test program to `exe` and runs only [`stand_in_waits`].
    fn start(exe: &Path) -> Self {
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

/// Only the stand-in runs this: it waits two minutes at most, until the
/// test that started it stops it.
#[test]
#[ignore = "run only by the swap-file tests, as their stand-in Gateway"]
fn stand_in_waits() {
    std::thread::sleep(Duration::from_secs(120));
}

impl Drop for StandIn {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Windows' own program folders only, as when the owner double-clicks a
/// file: a test run's `PATH` may put other programs first under the names
/// of Windows' own.
fn windows_path() -> String {
    let root = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let folders = [
        root.join("System32"),
        root.clone(),
        root.join(r"System32\WindowsPowerShell\v1.0"),
    ];
    folders.map(|folder| folder.display().to_string()).join(";")
}

/// A fixture holding the swap files, a built "new Gateway", an install
/// folder and a home folder. Their paths are as the temporary folder's
/// name gives them: on this laptop in Windows' short form (`CLEANR~1`), as
/// `%LOCALAPPDATA%` can be too, so the files must not depend on how a path
/// is written.
struct Stage {
    _fixture: Fixture,
    root: PathBuf,
}

impl Stage {
    fn new(test: &str) -> Self {
        let fixture = Fixture::new(test);
        let root = fixture.root().to_owned();
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for file in [SWAP, SWITCH_BACK] {
            fs::copy(repo.join(file), root.join(file)).unwrap();
        }
        fixture
            .write("target/release/runvil-gateway.exe", NEW)
            .write("home/readme.txt", "");
        fs::create_dir(root.join("install")).unwrap();
        Self {
            _fixture: fixture,
            root,
        }
    }

    fn install(&self, name: &str) -> PathBuf {
        self.root.join("install").join(name)
    }

    /// Runs one swap file with no input and returns what it printed.
    fn run(&self, file: &str) -> String {
        let finished = Command::new("cmd")
            .arg("/c")
            .arg(self.root.join(file))
            .env("SWAP_TEST_INSTALL", self.root.join("install"))
            .env("SWAP_TEST_HOME", self.root.join("home"))
            .env("PATH", windows_path())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        String::from_utf8_lossy(&finished.stdout).into_owned()
    }
}

#[test]
fn swap_goes_ahead_while_a_gateway_runs_from_another_folder() {
    let stage = Stage::new("swap_other_folder");
    fs::write(stage.install(EXE), "own").unwrap();
    let _test_gateway = StandIn::start(&stage.root.join("target/debug").join(EXE));
    let said = stage.run(SWAP);
    assert!(said.contains("Done: the new Gateway is in place"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), NEW);
    assert_eq!(fs::read_to_string(stage.install(KEPT)).unwrap(), "own");
}

#[test]
fn swap_stops_while_workshops_own_folder_runs_a_gateway() {
    let stage = Stage::new("swap_installed_runs");
    let _running = StandIn::start(&stage.install(EXE));
    let said = stage.run(SWAP);
    assert!(said.contains("still running"), "{said}");
    assert!(!said.contains(OLD_ADVICE), "{said}");
    assert!(said.contains("leave them running"), "{said}");
    assert!(!stage.install(KEPT).exists());
}

#[test]
fn switch_back_goes_ahead_while_a_gateway_runs_from_another_folder() {
    let stage = Stage::new("switch_back_other_folder");
    fs::write(stage.install(EXE), NEW).unwrap();
    fs::write(stage.install(KEPT), "own").unwrap();
    let _test_gateway = StandIn::start(&stage.root.join("target/debug").join(EXE));
    let said = stage.run(SWITCH_BACK);
    assert!(
        said.contains("Done: Workshop's own Gateway is back"),
        "{said}"
    );
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), "own");
    assert!(!stage.install(KEPT).exists());
}

#[test]
fn switch_back_stops_while_workshops_own_folder_runs_a_gateway() {
    let stage = Stage::new("switch_back_installed_runs");
    fs::write(stage.install(KEPT), "own").unwrap();
    let _running = StandIn::start(&stage.install(EXE));
    let said = stage.run(SWITCH_BACK);
    assert!(said.contains("still running"), "{said}");
    assert!(!said.contains(OLD_ADVICE), "{said}");
    assert!(said.contains("leave them running"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(KEPT)).unwrap(), "own");
}

#[test]
fn swap_after_a_runvil_update_keeps_the_updated_own_gateway() {
    let stage = Stage::new("swap_after_update");
    fs::write(stage.install(EXE), "updated own").unwrap();
    fs::write(stage.install(KEPT), "old own").unwrap();
    let said = stage.run(SWAP);
    assert!(said.contains("Done: the new Gateway is in place"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), NEW);
    assert_eq!(
        fs::read_to_string(stage.install(KEPT)).unwrap(),
        "updated own"
    );
    assert_eq!(fs::read_dir(stage.install("")).unwrap().count(), 2);
}

#[test]
fn swap_when_the_new_gateway_is_already_in_place_keeps_the_original() {
    let stage = Stage::new("swap_again");
    fs::write(stage.install(EXE), NEW).unwrap();
    fs::write(stage.install(KEPT), "own").unwrap();
    stage.run(SWAP);
    assert_eq!(fs::read_to_string(stage.install(KEPT)).unwrap(), "own");
}

#[test]
fn switch_back_after_a_runvil_update_changes_nothing() {
    let stage = Stage::new("switch_back_after_update");
    fs::write(stage.install(EXE), "updated own").unwrap();
    fs::write(stage.install(KEPT), "old own").unwrap();
    let said = stage.run(SWITCH_BACK);
    assert!(said.contains("already in use"), "{said}");
    assert_eq!(
        fs::read_to_string(stage.install(EXE)).unwrap(),
        "updated own"
    );
    assert_eq!(fs::read_to_string(stage.install(KEPT)).unwrap(), "old own");
}
