use std::fs;
use std::path::Path;

use super::automatic_install_refusal;
use crate::llama::place::{Folders, Repair};
use crate::llama::record::RECORD_FILE;
use crate::llama::scratch::Scratch;

const RECORD: &str = r#"{"tag":"b1","backend":"vulkan","asset":"a.zip","sha256":"00","size_bytes":1,"binary":"llama-server.exe","installed_at":"2026-11-18T08:00:00Z"}"#;

fn folders(root: &Path) -> Folders {
    Folders {
        install: root.join("llama.cpp"),
        download: root.join("llama.cpp.download"),
        staging: root.join("llama.cpp.staging"),
        rollback: root.join("llama.cpp.rollback"),
    }
}

#[test]
fn s13_41_installs_automatically_only_into_a_missing_or_empty_folder() {
    let dir = Scratch::new("auto-empty");
    let folders = folders(dir.path());
    assert_eq!(automatic_install_refusal(&folders, &Repair::Nothing), None);
    fs::create_dir(&folders.install).unwrap();
    assert_eq!(automatic_install_refusal(&folders, &Repair::Nothing), None);
    fs::write(folders.install.join("other.txt"), b"x").unwrap();
    let refusal = automatic_install_refusal(&folders, &Repair::Nothing).unwrap();
    assert!(
        refusal.contains("holds files that are not the Gateway's own llama.cpp install"),
        "{refusal}"
    );
}

#[test]
fn s13_41_an_install_whose_program_is_missing_is_not_called_someone_elses() {
    let dir = Scratch::new("auto-incomplete");
    let folders = folders(dir.path());
    fs::create_dir(&folders.install).unwrap();
    fs::write(folders.install.join(RECORD_FILE), RECORD).unwrap();
    let refusal = automatic_install_refusal(&folders, &Repair::Nothing).unwrap();
    assert!(
        refusal.contains("its record names a program that is not there"),
        "{refusal}"
    );
    assert!(!refusal.contains("not the Gateway's own"), "{refusal}");
}

#[test]
fn s13_15_s13_41_a_failed_repair_or_a_kept_rollback_stops_the_automatic_install() {
    let dir = Scratch::new("auto-rollback");
    let folders = folders(dir.path());
    let failed = Repair::Failed("in use".to_owned());
    let refusal = automatic_install_refusal(&folders, &failed).unwrap();
    assert!(refusal.contains("could not be put back"), "{refusal}");
    fs::create_dir(&folders.rollback).unwrap();
    fs::write(folders.rollback.join(RECORD_FILE), RECORD).unwrap();
    let refusal = automatic_install_refusal(&folders, &Repair::Nothing).unwrap();
    assert!(refusal.contains("could not be put back"), "{refusal}");
}

#[test]
fn s13_2_s13_41_a_record_naming_another_backend_is_not_the_gateways_own() {
    // The owner's answer of 2026-11-21 (OVERNIGHT-DECISIONS.md 97): a record
    // whose backend is none of the official builds' (the existing
    // Gateway's `cuda-blackwell`) marks a folder of someone else's.
    let dir = Scratch::new("auto-other-backend");
    let folders = folders(dir.path());
    fs::create_dir(&folders.install).unwrap();
    fs::write(
        folders.install.join(RECORD_FILE),
        RECORD.replace("vulkan", "cuda-blackwell"),
    )
    .unwrap();
    fs::write(folders.install.join("llama-server.exe"), b"x").unwrap();
    assert!(super::record::read(&folders.install).is_none());
    let refusal = automatic_install_refusal(&folders, &Repair::Nothing).unwrap();
    assert!(
        refusal.contains("holds files that are not the Gateway's own llama.cpp install"),
        "{refusal}"
    );
    for backend in super::record::BACKENDS {
        fs::write(
            folders.install.join(RECORD_FILE),
            RECORD.replace("vulkan", backend),
        )
        .unwrap();
        assert!(super::record::read(&folders.install).is_some(), "{backend}");
    }
}
