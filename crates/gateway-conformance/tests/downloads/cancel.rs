//! Joining, cancelling and resuming a download (S-18.15, S-18.17, S-18.4,
//! S-18.29), checksums (S-18.5) and the stop sequence (S-1.25).

use std::fs;
use std::time::Duration;

use gateway_conformance::http::{post_shutdown, request};
use gateway_fakes::hf::{self, FileOptions, HfConfig};
use serde_json::{Value, json};

use super::tests::{
    FILE, MODEL, REPO, finish, hf_root, library_row, page, refusal, repo_dir, requests_ending, row,
    rows, setup, start, wait_ended, wait_for,
};

/// Settings that send the model file at `rate` bytes a second.
fn slow(rate: u64) -> HfConfig {
    let mut config = HfConfig::default();
    config.files.insert(
        format!("{REPO}/{FILE}"),
        FileOptions {
            bytes_per_second: Some(rate),
            ..FileOptions::default()
        },
    );
    config
}

/// The mark of [`MODEL`]'s version, read.
fn mark(home: &gateway_conformance::TestHome) -> Value {
    let path = repo_dir(home, REPO).join(".runvil-Q4_K_M.cancelled");
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn s18_15_s18_17_s18_29_s18_4_a_cancelled_download_is_marked_and_resumes() {
    let setup = setup(
        "s18_17_cancel_marks_and_resumes",
        400_000,
        &slow(40_000),
        "",
    );
    let (found, home) = (&setup.found, &setup.home);
    let key = found.bearer();
    let [cookie, site] = page(found);
    let answer = start(found, &[&cookie, &site], &json!({"source": MODEL}));
    assert_eq!(answer.status, 202, "{}", answer.text());
    // The same source in another letter case joins the running job.
    let answer = start(
        found,
        &[&key],
        &json!({"source": "qwen/qwen3-4b-gguf:q4_k_m", "mmproj": false}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let joined = answer.json().unwrap();
    assert_eq!(
        (joined["id"].clone(), joined["source"].clone()),
        (json!(1), json!(MODEL))
    );
    let running = wait_for(found, 1, |row| row["bytes_done"].as_u64().unwrap() > 0);
    assert_eq!(running["status"], "running");
    assert_eq!(running["bytes_total"], 400_050);
    assert!(running["fraction"].as_f64().unwrap() < 1.0);
    // Cancelled at once, its mark written (S-18.17, S-18.29).
    let answer = request(found.port, "DELETE", "/admin/downloads/1", &[&key]).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap(), json!({"cancelled": true, "id": 1}));
    let cancelled = row(found, 1).unwrap();
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(cancelled["model"], Value::Null);
    assert_eq!(cancelled["bytes_per_second"], 0);
    let mark = mark(home);
    assert_eq!(mark["format"], 1);
    assert_eq!(mark["repo"], REPO);
    assert_eq!(mark["quant"], "Q4_K_M");
    assert_eq!(mark["transport"], "http");
    assert!(mark["cancelled_at"].as_u64().unwrap() > 1_700_000_000);
    let part = repo_dir(home, REPO).join(format!("{FILE}.part"));
    let kept = fs::metadata(&part).unwrap().len();
    assert!(kept > 0 && kept < 400_000, "{kept}");
    // No model; the version reads unfinished and resumable.
    assert_eq!(library_row(found, MODEL), None);
    let versions = request(
        found.port,
        "GET",
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF/versions",
        &[&key],
    )
    .unwrap();
    let versions = versions.json().unwrap();
    let version = versions["versions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["quant"] == json!("Q4_K_M"))
        .unwrap()
        .clone();
    assert_eq!(version["partly_downloaded"], true, "{version}");
    assert_eq!(version["resumable"], true, "{version}");
    // Cancelling again, an ended job: the same answer. No such job: 404.
    let answer = request(found.port, "DELETE", "/admin/downloads/1", &[&key]).unwrap();
    assert_eq!(answer.json().unwrap(), json!({"cancelled": true, "id": 1}));
    for id in ["9", "x", "-1"] {
        let path = format!("/admin/downloads/{id}");
        let answer = request(found.port, "DELETE", &path, &[&key]).unwrap();
        assert_eq!(
            refusal(&answer),
            (
                404,
                "download_not_found".to_owned(),
                format!("no download {id}")
            )
        );
    }
    // Started again, fast: it picks up where it stopped (S-18.4).
    hf::write_config(&hf_root(home), &HfConfig::default()).unwrap();
    let answer = start(found, &[&key], &json!({"source": MODEL}));
    assert_eq!(answer.status, 202, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["id"], 2);
    let done = wait_ended(found, 2);
    assert_eq!(done["status"], "done", "{done}");
    let fetched = requests_ending(home, &format!("/{FILE}"));
    let range = format!("bytes={kept}-");
    assert_eq!(
        fetched.last().unwrap().header("range"),
        Some(range.as_str())
    );
    assert_eq!(
        fs::read(repo_dir(home, REPO).join(FILE)).unwrap(),
        setup.bytes
    );
    assert!(!part.exists());
    // The mark is gone, and the model listed.
    assert!(
        !repo_dir(home, REPO)
            .join(".runvil-Q4_K_M.cancelled")
            .exists()
    );
    assert!(library_row(found, MODEL).is_some());
    assert_eq!(rows(found).len(), 2);
    finish(setup);
}

#[test]
fn s18_5_s18_29_a_failed_checksum_never_yields_a_model() {
    let mut config = HfConfig::default();
    config.files.insert(
        format!("{REPO}/{FILE}"),
        FileOptions {
            sha256: Some("ab".repeat(32)),
            ..FileOptions::default()
        },
    );
    let setup = setup("s18_5_a_failed_checksum", 20_000, &config, "");
    let (found, home) = (&setup.found, &setup.home);
    // A mark left by an earlier cancel goes once the job ends.
    let folder = repo_dir(home, REPO);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(".runvil-q4_k_m.cancelled"), b"{}").unwrap();
    let answer = start(found, &[&found.bearer()], &json!({"source": MODEL}));
    assert_eq!(answer.status, 202, "{}", answer.text());
    let failed = wait_ended(found, 1);
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["model"], Value::Null);
    let error = failed["error"].as_str().unwrap();
    assert!(
        error.starts_with(&format!(
            "{FILE} failed its checksum (expected sha256 {}, got ",
            "ab".repeat(32)
        )),
        "{error}"
    );
    assert!(error.ends_with("); the download was discarded"), "{error}");
    // Nothing kept: no file, no unfinished file, no record, no mark.
    assert!(
        super::tests::names(&folder).is_empty(),
        "{:?}",
        super::tests::names(&folder)
    );
    assert_eq!(library_row(found, MODEL), None);
    finish(setup);
}

#[test]
fn s1_25_s18_29_c3_7_a_running_download_is_marked_when_the_gateway_stops() {
    let super::tests::Setup {
        hf,
        gateway,
        found,
        home,
        ..
    } = setup("s1_25_the_stop_marks_downloads", 400_000, &slow(40_000), "");
    let answer = start(&found, &[&found.bearer()], &json!({"source": MODEL}));
    assert_eq!(answer.status, 202, "{}", answer.text());
    wait_for(&found, 1, |row| row["bytes_done"].as_u64().unwrap() > 0);
    let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
    assert_eq!(answer.status, 202);
    let finished = gateway.wait(Duration::from_secs(30)).unwrap();
    assert!(finished.status.success(), "{}", finished.stdout);
    let folder = repo_dir(&home, REPO);
    let mark: Value =
        serde_json::from_slice(&fs::read(folder.join(".runvil-Q4_K_M.cancelled")).unwrap())
            .unwrap();
    assert_eq!(mark["transport"], "http");
    assert!(folder.join(format!("{FILE}.part")).is_file());
    hf.stop().unwrap();
    home.remove().unwrap();
}
