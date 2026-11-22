use std::fs;
use std::path::Path;
use std::time::Duration;

use super::{Plan, downloading_text, install, megabytes, percent, phase_text};
use crate::llama::choose::{Choice, Platform};
use crate::llama::github::GitHub;
use crate::llama::place::Folders;
use crate::llama::record::RECORD_FILE;
use crate::llama::scratch::Scratch;
use crate::progress::Progress;
use crate::system::hardware::Hardware;

const RECORD: &str = r#"{"tag":"b1","backend":"vulkan","asset":"a.zip","sha256":"00","size_bytes":1,"binary":"llama-server.exe","installed_at":"2026-11-18T08:00:00Z"}"#;

/// Runs an install of the latest release into `folders` with GitHub out of
/// reach.
async fn install_into(folders: &Folders) -> Result<std::path::PathBuf, String> {
    let github = GitHub::new(Some("http://127.0.0.1:0"), None).unwrap();
    let progress = Progress::new();
    let hardware = Hardware::default();
    let plan = Plan {
        github: &github,
        folders,
        tag: None,
        choice: Choice {
            backend: "vulkan",
            automatic: true,
        },
        hardware: &hardware,
        platform: Platform::this(),
        backend_choice: "auto",
        progress: &progress,
        version_limit: Duration::from_secs(5),
    };
    install(&plan).await
}

fn folders(root: &Path, install: &Path) -> Folders {
    Folders {
        install: install.to_path_buf(),
        download: root.join("llama.cpp.download"),
        staging: root.join("llama.cpp.staging"),
        rollback: root.join("llama.cpp.rollback"),
    }
}

#[tokio::test]
async fn s13_15_the_repair_runs_before_every_install() {
    let dir = Scratch::new("repair-first");
    let folders = folders(dir.path(), &dir.join("llama.cpp"));
    fs::create_dir(&folders.rollback).unwrap();
    fs::write(folders.rollback.join(RECORD_FILE), RECORD).unwrap();
    let error = install_into(&folders).await.unwrap_err();
    assert!(error.starts_with("cannot reach GitHub"), "{error}");
    assert!(folders.install.join(RECORD_FILE).is_file());
    assert!(!folders.rollback.exists());
}

#[tokio::test]
async fn s13_15_an_install_stops_when_the_repair_fails_and_keeps_the_rollback() {
    let dir = Scratch::new("repair-fails");
    // The install folder's parent is missing, so the rename back fails.
    let folders = folders(dir.path(), &dir.join("missing").join("llama.cpp"));
    fs::create_dir(&folders.rollback).unwrap();
    fs::write(folders.rollback.join(RECORD_FILE), RECORD).unwrap();
    let error = install_into(&folders).await.unwrap_err();
    assert!(error.contains("could not be put back"), "{error}");
    assert!(folders.rollback.join(RECORD_FILE).is_file());
}

#[test]
fn s13_41_progress_texts_and_numbers() {
    assert_eq!(
        downloading_text("b12503", "vulkan", 42),
        "Installing llama.cpp b12503 (vulkan build): 42%"
    );
    assert_eq!(
        phase_text("b12503", "unpacking"),
        "Installing llama.cpp b12503: unpacking"
    );
    assert_eq!(percent(0, 0), 0);
    assert_eq!(percent(1, 3), 33);
    assert_eq!(percent(5, 3), 100);
    assert_eq!(percent(u64::MAX, u64::MAX), 100);
    assert_eq!(megabytes(38_603_975), "38.6");
    assert_eq!(megabytes(0), "0.0");
    assert_eq!(megabytes(999_999), "1.0");
}
