//! `GET-NEW-GATEWAY.cmd` on stand-in folders (`SWAP_TEST_INSTALL`,
//! `SWAP_TEST_HOME`), with a stand-in web server on 127.0.0.1 inside the
//! test (`SWAP_TEST_LINK`; it never asks for a sign-in), and the link maker.
//! Nothing here touches Google or any outside address.

#![cfg(windows)]

use std::fs;
use std::net::TcpListener;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ::swap_installer::payload;

use crate::fixture::Fixture;

use super::server::{Held, Reply, kit_zip, serve, zip_of};

const GET: &str = "GET-NEW-GATEWAY.cmd";
const EXE: &str = "runvil-gateway.exe";
const KEPT: &str = "runvil-gateway.exe.original";
/// A stand-in new Gateway: it carries the new Gateway's mark text.
const NEW: &str = "new runvil-gateway-v2 swap mark 5f0c9e2a-8b14-4d6e-a3c7-91d2e6b04f38";

/// The file in its own folder, plus install, home and temp folders.
struct Stage {
    fixture: Fixture,
}

impl Stage {
    fn new(test: &str) -> Self {
        let fixture = Fixture::new(test);
        let folder = fixture.root().join("get kit");
        fs::create_dir(&folder).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("share-kit");
        fs::copy(source.join(GET), folder.join(GET)).unwrap();
        fixture.write("home/readme.txt", "");
        fixture.write("temp/.keep", "");
        fs::remove_file(fixture.root().join("temp/.keep")).unwrap();
        Self { fixture }
    }

    fn install(&self, name: &str) -> PathBuf {
        self.fixture.root().join("install").join(name)
    }

    /// Makes the install folder holding Runvil's own Gateway.
    fn runvil(&self) {
        fs::create_dir(self.fixture.root().join("install")).unwrap();
        fs::write(self.install(EXE), "own").unwrap();
    }

    /// True while the temporary folder holds nothing (the file cleaned up).
    fn temp_is_empty(&self) -> bool {
        fs::read_dir(self.fixture.root().join("temp"))
            .unwrap()
            .next()
            .is_none()
    }

    /// Runs the file with the choice `pick`, no input, and the download
    /// address `link`; returns what it printed.
    fn run(&self, pick: &str, link: &str) -> String {
        self.run_with(pick, link, "20")
    }

    fn run_with(&self, pick: &str, link: &str, seconds: &str) -> String {
        self.run_full(pick, link, seconds, true)
    }

    /// As `run`; `powershell` false leaves Windows PowerShell off the path.
    fn run_full(&self, pick: &str, link: &str, seconds: &str, powershell: bool) -> String {
        let root = std::env::var_os("SystemRoot").unwrap();
        let path = Path::new(&root).join("System32");
        let file = self.fixture.root().join("get kit").join(GET);
        let finished = Command::new("cmd")
            .args(["/s", "/c"])
            .raw_arg(format!("\"\"{}\"\"", file.display()))
            .env("SWAP_TEST_INSTALL", self.fixture.root().join("install"))
            .env("SWAP_TEST_HOME", self.fixture.root().join("home"))
            .env("SWAP_TEST_LINK", link)
            .env("SWAP_TEST_TIMEOUT", seconds)
            .env("SWAP_TEST_CHOICE", pick)
            .env("TEMP", self.fixture.root().join("temp"))
            .env("TMP", self.fixture.root().join("temp"))
            .env(
                "PATH",
                if powershell {
                    format!(
                        "{};{};{}",
                        path.display(),
                        Path::new(&root).display(),
                        path.join("WindowsPowerShell/v1.0").display()
                    )
                } else {
                    // cmd.exe and findstr, but no PowerShell.
                    let bin = self.fixture.root().join("bin");
                    fs::create_dir_all(&bin).unwrap();
                    for tool in ["findstr.exe", "choice.exe"] {
                        fs::copy(path.join(tool), bin.join(tool)).unwrap();
                    }
                    bin.display().to_string()
                },
            )
            .stdin(Stdio::null())
            .output()
            .unwrap();
        String::from_utf8_lossy(&finished.stdout).into_owned()
    }

    /// Asserts Runvil's folder is as `runvil` made it and the temp is clean.
    fn assert_untouched(&self, said: &str) {
        assert!(said.contains("Nothing in Runvil was changed"), "{said}");
        assert_eq!(fs::read_to_string(self.install(EXE)).unwrap(), "own");
        assert!(!self.install(KEPT).exists());
        assert!(self.temp_is_empty(), "the temporary folder was left");
    }
}

/// An address nothing listens on.
fn closed_address() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://{}/file.zip", listener.local_addr().unwrap())
}

#[test]
fn get_swap_from_a_good_zip() {
    let stage = Stage::new("get_swap");
    stage.runvil();
    let link = serve(Reply::Body(kit_zip(NEW.as_bytes())));
    let said = stage.run("S", &link);
    assert!(said.contains("In use now: Runvil's own"), "{said}");
    assert!(said.contains("Done: the new Gateway is in place"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), NEW);
    assert_eq!(fs::read_to_string(stage.install(KEPT)).unwrap(), "own");
    assert!(stage.temp_is_empty(), "the temporary folder was left");
}

#[test]
fn get_swap_after_a_runvil_update_keeps_the_updated_own_gateway() {
    let stage = Stage::new("get_after_update");
    stage.runvil();
    fs::write(stage.install(EXE), "updated own").unwrap();
    fs::write(stage.install(KEPT), "old own").unwrap();
    let link = serve(Reply::Body(kit_zip(NEW.as_bytes())));
    let said = stage.run("S", &link);
    assert!(said.contains("Done: the new Gateway is in place"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), NEW);
    assert_eq!(
        fs::read_to_string(stage.install(KEPT)).unwrap(),
        "updated own"
    );
    assert_eq!(fs::read_dir(stage.install("")).unwrap().count(), 2);
}

#[test]
fn get_swap_again_replaces_only_the_new_gateway() {
    let stage = Stage::new("get_again");
    stage.runvil();
    fs::rename(stage.install(EXE), stage.install(KEPT)).unwrap();
    fs::write(stage.install(EXE), format!("older {NEW}")).unwrap();
    let link = serve(Reply::Body(kit_zip(NEW.as_bytes())));
    let said = stage.run("S", &link);
    assert!(said.contains("In use now: the new Gateway"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), NEW);
    assert_eq!(fs::read_to_string(stage.install(KEPT)).unwrap(), "own");
}

#[test]
fn get_switch_back_puts_runvils_own_gateway_back() {
    let stage = Stage::new("get_switch");
    stage.runvil();
    fs::rename(stage.install(EXE), stage.install(KEPT)).unwrap();
    fs::write(stage.install(EXE), NEW).unwrap();
    let said = stage.run("B", &closed_address());
    assert!(
        said.contains("Done: Runvil's own Gateway is back"),
        "{said}"
    );
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), "own");
    assert!(!stage.install(KEPT).exists());
}

#[test]
fn get_switch_back_after_a_runvil_update_changes_nothing() {
    let stage = Stage::new("get_switch_updated");
    stage.runvil();
    fs::write(stage.install(KEPT), "old own").unwrap();
    let said = stage.run("B", &closed_address());
    assert!(said.contains("already in use"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), "own");
    assert_eq!(fs::read_to_string(stage.install(KEPT)).unwrap(), "old own");
}

#[test]
fn get_quit_changes_nothing() {
    let stage = Stage::new("get_quit");
    stage.runvil();
    let said = stage.run("Q", &closed_address());
    assert!(said.contains("Nothing was changed"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), "own");
    assert!(!stage.install(KEPT).exists());
}

#[test]
fn get_refuses_a_zip_that_cannot_be_unpacked() {
    let stage = Stage::new("get_bad_zip");
    stage.runvil();
    let link = serve(Reply::Body(b"PK this is not really a zip".to_vec()));
    let said = stage.run("S", &link);
    assert!(said.contains("could not be unpacked"), "{said}");
    stage.assert_untouched(&said);
}

#[test]
fn get_refuses_a_zip_whose_gateway_has_no_mark() {
    let stage = Stage::new("get_no_mark");
    stage.runvil();
    let link = serve(Reply::Body(kit_zip(b"some other program")));
    let said = stage.run("S", &link);
    assert!(said.contains("The check failed"), "{said}");
    stage.assert_untouched(&said);
}

#[test]
fn get_refuses_a_zip_with_the_wrong_checksum() {
    let stage = Stage::new("get_bad_sum");
    stage.runvil();
    let wrong = format!("{}  {EXE}\n", "0".repeat(64));
    let zip = zip_of(&[(EXE, NEW.as_bytes()), ("SHA256SUMS.txt", wrong.as_bytes())]);
    let said = stage.run("S", &serve(Reply::Body(zip)));
    assert!(said.contains("does not match its"), "{said}");
    stage.assert_untouched(&said);
    // The right checksum for the same bytes is accepted.
    let right = format!(
        "{}  {EXE}\n",
        crate::swap_installer::hex(&payload::sha256(NEW.as_bytes()))
    );
    let zip = zip_of(&[(EXE, NEW.as_bytes()), ("SHA256SUMS.txt", right.as_bytes())]);
    let said = stage.run("S", &serve(Reply::Body(zip)));
    assert!(said.contains("Done: the new Gateway is in place"), "{said}");
}

#[test]
fn get_says_so_when_an_html_page_comes_back() {
    let stage = Stage::new("get_html");
    stage.runvil();
    let page = b"<!DOCTYPE html><html><body>Google Drive: can't scan this file</body></html>";
    let said = stage.run("S", &serve(Reply::Body(page.to_vec())));
    assert!(said.contains("did not lead to the file"), "{said}");
    assert!(said.contains("Anyone with the link"), "{said}");
    stage.assert_untouched(&said);
}

#[test]
fn get_says_so_when_the_address_cannot_be_reached() {
    let stage = Stage::new("get_unreachable");
    stage.runvil();
    let said = stage.run("S", &closed_address());
    assert!(said.contains("Could not download"), "{said}");
    stage.assert_untouched(&said);
}

#[test]
fn get_gives_up_when_the_server_never_answers() {
    let stage = Stage::new("get_silent");
    stage.runvil();
    let started = Instant::now();
    let said = stage.run_with("S", &serve(Reply::Silent), "3");
    assert!(said.contains("too slow"), "{said}");
    assert!(started.elapsed() < Duration::from_secs(30));
    stage.assert_untouched(&said);
}

#[test]
fn get_stops_when_runvil_is_not_installed() {
    let stage = Stage::new("get_missing");
    let said = stage.run("S", &closed_address());
    assert!(said.contains("Runvil is not installed"), "{said}");
    assert!(!said.contains("gateway-v2"), "{said}");
    assert!(!stage.fixture.root().join("install").exists());
    assert!(stage.temp_is_empty());
}

#[test]
fn get_stops_while_runvils_gateway_is_running() {
    let stage = Stage::new("get_running");
    stage.runvil();
    let link = serve(Reply::Body(kit_zip(NEW.as_bytes())));
    // A file held open without sharing counts as a running program.
    let held = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(stage.install(EXE))
        .unwrap();
    let said = stage.run("S", &link);
    drop(held);
    assert!(said.contains("still running"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), "own");
    assert!(!stage.install(KEPT).exists());
    assert!(stage.temp_is_empty());
}

#[test]
fn get_link_maker_accepts_both_drive_link_shapes() {
    let id = "1AbC-d_9";
    for link in [
        format!("https://drive.google.com/file/d/{id}/view?usp=sharing"),
        format!("https://drive.google.com/file/d/{id}/view"),
        format!("https://drive.google.com/file/d/{id}"),
        format!("https://drive.google.com/open?id={id}"),
        format!("https://drive.google.com/open?usp=sharing&id={id}"),
    ] {
        assert_eq!(super::file_id(&link).as_deref(), Ok(id), "{link}");
    }
}

#[test]
fn get_link_maker_refuses_other_links() {
    for link in [
        "",
        "https://drive.google.com/",
        "https://drive.google.com/file/d//view",
        "https://drive.google.com/file/d/a b/view",
        "https://drive.google.com/file/d/a%20b/view",
        "https://drive.google.com/open?id=",
        "https://drive.google.com/open?id=a/b",
        "http://drive.google.com/file/d/abc/view",
        "https://drive.google.com.example.com/file/d/abc/view",
        "https://example.com/file/d/abc/view",
        "https://docs.google.com/document/d/abc/edit",
        "abc",
    ] {
        assert!(super::file_id(link).is_err(), "{link}");
    }
}

#[test]
fn get_link_maker_fills_in_the_address_once_and_keeps_windows_line_endings() {
    let template = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("share-kit")
            .join(GET),
    )
    .unwrap();
    assert_eq!(template.matches("@@DOWNLOAD_ADDRESS@@").count(), 1);
    let made = super::make(&template, "https://drive.google.com/file/d/Zz9_-/view").unwrap();
    assert!(!made.contains("@@DOWNLOAD_ADDRESS@@"));
    assert!(made.contains("set \"LINK=https://drive.google.com/uc?export=download&id=Zz9_-\"\r\n"));
    assert!(!made.replace("\r\n", "").contains('\n'));
    assert_eq!(
        made.len() - template.len(),
        "https://drive.google.com/uc?export=download&id=Zz9_-".len() - "@@DOWNLOAD_ADDRESS@@".len()
    );
    assert!(super::make(&template, "https://example.com/x").is_err());
    assert!(
        super::make(
            "nothing to fill",
            "https://drive.google.com/file/d/abc/view"
        )
        .is_err()
    );
}

#[test]
fn get_gives_up_when_the_server_trickles_past_the_whole_time_limit() {
    let stage = Stage::new("get_trickle");
    stage.runvil();
    let started = Instant::now();
    let said = stage.run_with("S", &serve(Reply::Trickle), "4");
    assert!(said.contains("too slow"), "{said}");
    assert!(started.elapsed() < Duration::from_secs(30));
    stage.assert_untouched(&said);
}

#[test]
fn get_says_so_when_windows_powershell_cannot_be_started() {
    let stage = Stage::new("get_no_powershell");
    stage.runvil();
    let said = stage.run_full("S", &closed_address(), "20", false);
    assert!(
        said.contains("Windows PowerShell could not be started"),
        "{said}"
    );
    assert!(!said.contains("too slow"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), "own");
    assert!(!stage.install(KEPT).exists());
    assert!(stage.temp_is_empty());
}

#[test]
fn get_checks_again_that_runvils_gateway_is_not_running_before_the_swap() {
    let stage = Stage::new("get_started_meanwhile");
    stage.runvil();
    let held = Held::default();
    let link = serve(Reply::Lock(
        kit_zip(NEW.as_bytes()),
        stage.install(EXE),
        Arc::clone(&held),
    ));
    let said = stage.run("S", &link);
    let _ = held.lock().unwrap().take();
    assert!(said.contains("still running"), "{said}");
    assert!(!said.contains("Done:"), "{said}");
    assert_eq!(fs::read_to_string(stage.install(EXE)).unwrap(), "own");
    assert!(!stage.install(KEPT).exists());
    assert!(stage.temp_is_empty());
}
