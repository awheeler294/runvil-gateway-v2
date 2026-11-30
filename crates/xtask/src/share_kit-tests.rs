//! The share kit's two files on stand-in folders (`SWAP_TEST_INSTALL`,
//! `SWAP_TEST_HOME`), run from an unpacked folder with a space in its name,
//! and the zip made from stand-in files; no release build.

#![cfg(windows)]

use std::fs;
use std::io::{Cursor, Read as _};
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ::swap_installer::payload;

use crate::fixture::Fixture;

const SWAP: &str = "SWAP-IN-NEW-GATEWAY.cmd";
const SWITCH_BACK: &str = "SWITCH-BACK-GATEWAY.cmd";
const EXE: &str = "runvil-gateway.exe";
const KEPT: &str = "runvil-gateway.exe.original";
/// A stand-in new Gateway: it carries the new Gateway's mark text.
const NEW: &str = "new runvil-gateway-v2 swap mark 5f0c9e2a-8b14-4d6e-a3c7-91d2e6b04f38";

/// An unpacked kit (the two files and a "new Gateway" beside them), an
/// install folder and a home folder, all temporary.
struct Stage {
    fixture: Fixture,
    kit: PathBuf,
}

impl Stage {
    fn new(test: &str) -> Self {
        Self::in_folder(test, "unpacked kit")
    }

    /// The kit unpacked into a folder called `folder`.
    fn in_folder(test: &str, folder: &str) -> Self {
        let fixture = Fixture::new(test);
        let kit = fixture.root().join(folder);
        fs::create_dir(&kit).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("share-kit");
        for file in [SWAP, SWITCH_BACK] {
            fs::copy(source.join(file), kit.join(file)).unwrap();
        }
        fs::write(kit.join(EXE), NEW).unwrap();
        fixture.write("home/readme.txt", "");
        Self { fixture, kit }
    }

    fn install(&self, name: &str) -> PathBuf {
        self.fixture.root().join("install").join(name)
    }

    /// Makes the install folder holding Workshop's own Gateway.
    fn workshop(&self) {
        fs::create_dir(self.fixture.root().join("install")).unwrap();
        fs::write(self.install(EXE), "own").unwrap();
    }

    /// Runs one kit file with no input and returns what it printed.
    fn run(&self, file: &str) -> String {
        let root = std::env::var_os("SystemRoot").unwrap();
        let path = Path::new(&root).join("System32");
        let finished = Command::new("cmd")
            .args(["/s", "/c"])
            .raw_arg(format!("\"\"{}\"\"", self.kit.join(file).display()))
            .env("SWAP_TEST_INSTALL", self.fixture.root().join("install"))
            .env("SWAP_TEST_HOME", self.fixture.root().join("home"))
            .env(
                "PATH",
                format!(
                    "{};{};{}",
                    path.display(),
                    Path::new(&root).display(),
                    path.join("WindowsPowerShell/v1.0").display()
                ),
            )
            .stdin(Stdio::null())
            .output()
            .unwrap();
        String::from_utf8_lossy(&finished.stdout).into_owned()
    }
}

#[test]
fn kit_swap_works_from_an_unpacked_folder_anywhere() {
    let stage = Stage::new("kit_swap");
    stage.workshop();
    let said = stage.run(SWAP);
    assert!(said.contains("Done: the new Gateway is in place"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), NEW);
    assert_eq!(fs::read_to_string(stage.install(KEPT)).unwrap(), "own");
}

#[test]
fn kit_switch_back_works_from_an_unpacked_folder_anywhere() {
    let stage = Stage::new("kit_switch");
    stage.workshop();
    fs::rename(stage.install(EXE), stage.install(KEPT)).unwrap();
    fs::write(stage.install(EXE), NEW).unwrap();
    let said = stage.run(SWITCH_BACK);
    assert!(
        said.contains("Done: Runvil's own Gateway is back"),
        "{said}"
    );
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), "own");
    assert!(!stage.install(KEPT).exists());
}

#[test]
fn kit_files_stop_with_a_clear_message_when_runvil_is_missing() {
    let stage = Stage::new("kit_missing");
    for file in [SWAP, SWITCH_BACK] {
        let said = stage.run(file);
        assert!(said.contains("Runvil is not installed"), "{said}");
        assert!(!said.contains("gateway-v2"), "{said}");
    }
    assert!(!stage.fixture.root().join("install").exists());
    // Runvil's folder is there but holds no Gateway: the swap changes nothing.
    fs::create_dir(stage.fixture.root().join("install")).unwrap();
    let said = stage.run(SWAP);
    assert!(said.contains("Runvil is not installed"), "{said}");
    assert!(!stage.install(EXE).exists());
}

#[test]
fn kit_swap_then_switch_back_leaves_workshops_own_gateway() {
    let stage = Stage::new("kit_round_trip");
    stage.workshop();
    stage.run(SWAP);
    stage.run(SWITCH_BACK);
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), "own");
    assert!(!stage.install(KEPT).exists());
}

#[test]
fn kit_zip_holds_exactly_the_five_files_and_its_sha256_matches() {
    let fixture = Fixture::new("kit_zip");
    let source = fixture.root().join("kit");
    for name in [SWAP, SWITCH_BACK, "READ-ME-FIRST.txt"] {
        fixture.write(&format!("kit/{name}"), name);
    }
    let made = super::make_zip(b"gateway bytes", &source).unwrap();
    let folder = fixture.root().join("out");
    let zip_path = crate::swap_installer::write_pair(&folder, super::ZIP, &made).unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(zip_path).unwrap()).unwrap();
    let mut names: Vec<String> = zip
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "READ-ME-FIRST.txt",
            "SHA256SUMS.txt",
            "SWAP-IN-NEW-GATEWAY.cmd",
            "SWITCH-BACK-GATEWAY.cmd",
            "runvil-gateway.exe"
        ]
    );
    let mut sums = String::new();
    zip.by_name("SHA256SUMS.txt")
        .unwrap()
        .read_to_string(&mut sums)
        .unwrap();
    let gateway_hex = crate::swap_installer::hex(&payload::sha256(b"gateway bytes"));
    assert_eq!(sums, format!("{gateway_hex}  runvil-gateway.exe\n"));
    let line = fs::read_to_string(folder.join(format!("{}.sha256", super::ZIP))).unwrap();
    let whole = fs::read(folder.join(super::ZIP)).unwrap();
    let hex = crate::swap_installer::hex(&payload::sha256(&whole));
    assert_eq!(line, format!("{hex}  {}\n", super::ZIP));
}

#[test]
fn kit_zip_is_refused_when_a_kit_file_is_missing() {
    let fixture = Fixture::new("kit_zip_missing");
    let error = super::make_zip(b"g", fixture.root()).unwrap_err();
    assert!(error.contains("SWAP-IN-NEW-GATEWAY.cmd"), "{error}");
}

#[test]
fn kit_files_work_from_a_folder_named_with_brackets_and_an_ampersand() {
    let name = "kit (1) & x";
    let stage = Stage::in_folder("kit_odd_name", name);
    let said = stage.run(SWITCH_BACK);
    assert!(said.contains("Runvil is not installed"), "{said}");
    assert!(said.contains(name) || said.contains("install"), "{said}");
    let said = stage.run(SWAP);
    assert!(said.contains("Runvil is not installed"), "{said}");
    stage.workshop();
    fs::remove_file(stage.kit.join(EXE)).unwrap();
    let said = stage.run(SWAP);
    assert!(
        said.contains(&format!("{name}\\{EXE} is missing")),
        "{said}"
    );
    fs::write(stage.kit.join(EXE), NEW).unwrap();
    let said = stage.run(SWAP);
    assert!(said.contains("Done: the new Gateway is in place"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(KEPT)).unwrap(), "own");
    let said = stage.run(SWITCH_BACK);
    assert!(said.contains("Runvil's own Gateway is back"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), "own");
}

#[test]
fn kit_swap_after_a_runvil_update_keeps_the_updated_own_gateway() {
    let stage = Stage::new("kit_swap_after_update");
    stage.workshop();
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
fn kit_switch_back_after_a_runvil_update_changes_nothing() {
    let stage = Stage::new("kit_switch_after_update");
    stage.workshop();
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

#[test]
fn kit_text_files_in_the_zip_use_windows_line_endings() {
    let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("share-kit");
    let made = super::make_zip(b"g", &kit).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(made.file)).unwrap();
    for name in ["READ-ME-FIRST.txt", SWAP, SWITCH_BACK] {
        let mut text = String::new();
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(
            !text.replace("\r\n", "").contains('\n'),
            "{name} has a bare LF"
        );
        assert!(text.contains("\r\n"), "{name}");
    }
}
