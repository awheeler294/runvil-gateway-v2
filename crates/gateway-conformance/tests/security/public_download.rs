//! Downloading `cloudflared` the first time the public address is turned
//! on, from outside (S-3.21, milestone 18.6): from the fake GitHub only,
//! standing in for Cloudflare's official releases, whose file is the
//! stand-in `fake-cloudflared`, checked against the checksum the release
//! notes publish. A failure is 500 `apply_reload_failed` and leaves
//! nothing written: no settings, no program.

use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::{GatewayCommand, RunningGateway, TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::cloudflared::{self, DEFAULT_ADDRESS, TunnelConfig};
use gateway_fakes::github::{self, Asset, GithubConfig, Release};
use gateway_fakes::sha256_hex;
use serde_json::Value;

use super::public_address::{apply, entry, folder, gone, page, stage};
use super::tests::finish;

/// Cloudflare's repository.
const REPO: &str = "cloudflare/cloudflared";

/// The release file for this computer (the tests run on 64-bit Windows).
const FILE: &str = "cloudflared-windows-amd64.exe";

/// A Gateway finding GitHub at a fake whose latest `cloudflared` release
/// holds the stand-in, its notes publishing `sum` for it (`None`: its
/// own checksum).
fn start_with(test: &str, sum: Option<&str>) -> (TestHome, RunningGateway, Discovery, FakeServer) {
    let home = TestHome::new(test).unwrap();
    let root = home.root().join("github");
    fs::create_dir_all(&root).unwrap();
    let bytes = fs::read(fake_exe("fake-cloudflared").unwrap()).unwrap();
    fs::write(root.join(FILE), &bytes).unwrap();
    let sum = sum.map_or_else(|| sha256_hex(&bytes), str::to_owned);
    github::write_config(
        &root,
        &GithubConfig {
            repo: Some(REPO.to_owned()),
            releases: vec![Release {
                tag_name: "2026.11.2".to_owned(),
                prerelease: false,
                body: format!("SHA256 Checksums:\n```\n{FILE}: {sum}\n```\n"),
                assets: vec![Asset::new(FILE, FILE)],
                ..Release::default()
            }],
            ..GithubConfig::default()
        },
    )
    .unwrap();
    let server = FakeServer::start(&fake_exe("fake-github").unwrap(), &root).unwrap();
    let command = GatewayCommand::new(&home).env("RUNVIL_GITHUB_API_URL", server.url());
    let (gateway, found) = start_live(&home, command).unwrap();
    (home, gateway, found, server)
}

#[test]
fn s3_21_the_first_turn_on_downloads_cloudflared_checked() {
    let (home, gateway, found, server) = start_with("s3_21_first_turn_on_downloads", None);
    // Nothing is downloaded before it is turned on.
    assert!(!folder(&home).join(FILE).exists());
    assert!(!folder(&home).join("cloudflared.exe").exists());
    let staged = stage(&found, &page(&found), true, "");
    assert_eq!(staged.status, 200, "{}", staged.text());
    assert!(!folder(&home).join("cloudflared.exe").exists());
    let applied = apply(&found, &page(&found));
    assert_eq!(applied.status, 200, "{}", applied.text());
    let now = entry(&found);
    assert_eq!(now["state"], "running", "{now}");
    assert_eq!(now["address"], DEFAULT_ADDRESS);
    let program = folder(&home).join("cloudflared.exe");
    assert_eq!(
        fs::read(&program).unwrap(),
        fs::read(fake_exe("fake-cloudflared").unwrap()).unwrap()
    );
    assert!(!folder(&home).join("download").exists());
    let runs = cloudflared::runs(&program).unwrap();
    assert_eq!(runs.len(), 1);
    // Turned off and on again: no second download.
    let downloads = || {
        gateway_fakes::record::requests(&home.root().join("github"))
            .unwrap()
            .iter()
            .filter(|request| request.path().ends_with(FILE))
            .count()
    };
    assert_eq!(downloads(), 1);
    assert_eq!(stage(&found, &[found.bearer()], false, "").status, 200);
    assert_eq!(apply(&found, &[found.bearer()]).status, 200);
    assert!(gone(&runs[0]));
    assert_eq!(stage(&found, &page(&found), true, "").status, 200);
    assert_eq!(apply(&found, &page(&found)).status, 200);
    assert_eq!(downloads(), 1);
    drop(server);
    finish(home, gateway);
}

#[test]
fn s3_21_s2_9_a_download_that_fails_its_check_writes_nothing() {
    let wrong = "0".repeat(64);
    let (home, gateway, found, server) = start_with("s3_21_download_fails_check", Some(&wrong));
    let before = fs::read_to_string(settings_path(&home)).unwrap();
    assert_eq!(stage(&found, &page(&found), true, "").status, 200);
    let applied = apply(&found, &page(&found));
    assert_eq!(applied.status, 500, "{}", applied.text());
    let error = &applied.json().unwrap()["error"];
    assert_eq!(error["code"], "apply_reload_failed");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.starts_with("the public address could not start: ")
            && message.contains("checksum mismatch"),
        "{message}"
    );
    assert_eq!(fs::read_to_string(settings_path(&home)).unwrap(), before);
    assert!(!folder(&home).join("cloudflared.exe").exists());
    assert!(!folder(&home).join("download").exists());
    let now = entry(&found);
    assert_eq!(now["state"], "off");
    assert_eq!(now["error"], Value::Null);
    drop(server);
    finish(home, gateway);
}

#[test]
fn s3_21_a_kept_program_that_does_not_match_its_record_is_downloaded_again() {
    let (home, gateway, found, server) = start_with("s3_21_kept_program_mismatch", None);
    // A program kept from before, whose record does not match it.
    let exe = fake_exe("fake-cloudflared").unwrap();
    let kept = cloudflared::install(&exe, &folder(&home), &TunnelConfig::default()).unwrap();
    cloudflared::write_record(&kept, &"0".repeat(64)).unwrap();
    assert_eq!(stage(&found, &page(&found), true, "").status, 200);
    let applied = apply(&found, &page(&found));
    assert_eq!(applied.status, 200, "{}", applied.text());
    assert_eq!(entry(&found)["state"], "running");
    let downloads = gateway_fakes::record::requests(&home.root().join("github"))
        .unwrap()
        .iter()
        .filter(|request| request.path().ends_with(FILE))
        .count();
    assert_eq!(downloads, 1);
    let record = fs::read_to_string(folder(&home).join("cloudflared.exe.sha256")).unwrap();
    assert_eq!(record.trim(), sha256_hex(&fs::read(&exe).unwrap()));
    drop(server);
    finish(home, gateway);
}

#[test]
fn s3_21_a_kept_program_without_its_record_is_never_run() {
    let (home, gateway, found, tool) =
        super::public_address::start_with("s3_21_kept_program_no_record", &TunnelConfig::default());
    fs::remove_file(folder(&home).join("cloudflared.exe.sha256")).unwrap();
    assert_eq!(stage(&found, &page(&found), true, "").status, 200);
    // Removed, and downloaded again: the tests' GitHub answers nothing.
    let applied = apply(&found, &page(&found));
    assert_eq!(applied.status, 500, "{}", applied.text());
    assert_eq!(
        applied.json().unwrap()["error"]["code"],
        "apply_reload_failed"
    );
    assert!(!tool.exists());
    assert!(cloudflared::runs(&tool).unwrap().is_empty());
    finish(home, gateway);
}
