//! A repo's versions, `GET /admin/hf/model/{owner}/{name}/versions`, from
//! outside: their sizes, the preferred one and what is already in the
//! models folder (S-17.16 to S-17.21), and Hugging Face's refusals
//! (S-17.17).

use std::fs;
use std::path::PathBuf;

use gateway_conformance::TestHome;
use gateway_conformance::discovery::settings_path;
use gateway_fakes::hf::{self, HfConfig};
use gateway_fakes::rule::Rule;
use gateway_fakes::sha256_hex;
use serde_json::json;

use super::tests::{REPO, cookie, finish, get, hf_root, refusal, setup};

/// `<models>/Qwen/Qwen3-4B-GGUF`.
fn repo_dir(home: &TestHome) -> PathBuf {
    settings_path(home)
        .parent()
        .unwrap()
        .join("models")
        .join("Qwen")
        .join("Qwen3-4B-GGUF")
}

#[test]
fn c8_5_s17_17_s17_18_s17_19_s17_20_the_versions_and_what_is_already_downloaded() {
    let setup = setup("c8_5_s17_17_versions", &HfConfig::default(), &[]);
    let dir = repo_dir(&setup.home);
    fs::create_dir_all(&dir).unwrap();
    // Q4_K_M downloaded with its record, the projector too; Q8_0 begun.
    fs::write(dir.join("Qwen3-4B-Q4_K_M.gguf"), [1; 400]).unwrap();
    fs::write(dir.join("mmproj-Qwen3-4B-f16.gguf"), [3; 50]).unwrap();
    let record = json!({
        "model": [{"path": "Qwen3-4B-Q4_K_M.gguf", "size": 400, "sha256": sha256_hex(&[1; 400])}],
        "mmproj": null, "helpers": []
    });
    fs::write(dir.join(".runvil-Q4_K_M.json"), record.to_string()).unwrap();
    fs::write(dir.join("Qwen3-4B-Q8_0.gguf.part"), [2; 300]).unwrap();

    let path = format!("/admin/hf/model/{REPO}/versions?ignored=1");
    let answer = get(&setup.found, &path, &[&setup.found.bearer()]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.header("content-type"), Some("application/json"));
    let listed = answer.json().unwrap();
    assert_eq!(
        listed,
        json!({
            "repo": REPO,
            "versions": [
                {
                    "file": "Qwen3-4B-Q8_0.gguf", "quant": "Q8_0",
                    "size_bytes": 800, "download_bytes": 850,
                    "downloaded": false, "partly_downloaded": true, "remaining_bytes": 500,
                    "unfinished_transport": "http", "resumable": true, "has_update": false,
                    "missing_helper_file": null, "missing_helper_bytes": 0
                },
                {
                    "file": "Qwen3-4B-Q4_K_M.gguf", "quant": "Q4_K_M",
                    "size_bytes": 400, "download_bytes": 450,
                    "downloaded": true, "partly_downloaded": false, "remaining_bytes": null,
                    "unfinished_transport": null, "resumable": false, "has_update": false,
                    "missing_helper_file": null, "missing_helper_bytes": 0
                }
            ],
            "vision": true,
            "default_version": "Q4_K_M",
            "from_disk": false
        })
    );
    // The page sees the same, and the key no paths of this computer.
    assert!(!answer.text().contains(&*dir.to_string_lossy()));
    let page = get(
        &setup.found,
        &path,
        &[&cookie(&setup.found), "Sec-Fetch-Site: same-origin"],
    );
    assert_eq!(page.json().unwrap(), listed);

    // A version published again with the same size is an update.
    let record = json!({
        "model": [{"path": "Qwen3-4B-Q4_K_M.gguf", "size": 400, "sha256": "0".repeat(64)}],
        "mmproj": null, "helpers": []
    });
    fs::write(dir.join(".runvil-Q4_K_M.json"), record.to_string()).unwrap();
    let listed = get(&setup.found, &path, &[&setup.found.bearer()])
        .json()
        .unwrap();
    assert_eq!(listed["versions"][1]["downloaded"], json!(true));
    assert_eq!(listed["versions"][1]["has_update"], json!(true));
    finish(setup);
}

#[test]
fn s17_17_the_version_list_s_refusals() {
    let config = HfConfig {
        rules: vec![
            Rule::new("/api/models/Qwen/Qwen3-4B-GGUF/tree", 500, "down").times(1),
            Rule::new("/api/models/Qwen/Qwen3-4B-GGUF/tree", 400, "bad").times(1),
        ],
        ..HfConfig::default()
    };
    let setup = setup("s17_17_version_list_refusals", &config, &[]);
    hf::add_file(&hf_root(&setup.home), "acme/Plain", "README.md", b"no gguf").unwrap();
    let key = setup.found.bearer();
    let ask = |repo: &str| {
        refusal(&get(
            &setup.found,
            &format!("/admin/hf/model/{repo}/versions"),
            &[&key],
        ))
    };
    assert_eq!(
        ask(REPO),
        (
            502,
            "model_lookup_failed".to_owned(),
            format!("Could not list the versions of {REPO}: Hugging Face answered 500 for {REPO}")
        )
    );
    assert_eq!(
        ask(REPO),
        (
            400,
            "upstream_client_error".to_owned(),
            format!("Hugging Face answered 400 for {REPO}")
        )
    );
    assert_eq!(
        ask("nobody/nothing"),
        (
            404,
            "model_not_found".to_owned(),
            "Hugging Face answered 401 for nobody/nothing".to_owned()
        )
    );
    assert_eq!(
        ask("acme/Locked-GGUF"),
        (
            403,
            "model_access_denied".to_owned(),
            "Hugging Face answered 401 for acme/Locked-GGUF".to_owned()
        )
    );
    let plain = get(&setup.found, "/admin/hf/model/acme/Plain/versions", &[&key]);
    assert_eq!(plain.status, 200, "{}", plain.text());
    assert_eq!(plain.json().unwrap()["versions"], json!([]));
    assert_eq!(plain.json().unwrap()["default_version"], json!(null));
    finish(setup);
}
