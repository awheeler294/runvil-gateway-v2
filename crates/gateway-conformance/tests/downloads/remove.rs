//! Remove from disk, from outside (S-19.24 to S-19.26, S-19.28, C-8.5):
//! `POST /admin/library/remove` and `POST /admin/library/remove-preview`
//! on versions the built Gateway downloaded itself from the fake Hugging
//! Face, and the files it leaves in its models folder; its refusals, which
//! delete nothing (a model answering a request, a download writing the
//! repo); a deletion that fails; and who may call the routes (S-3.3).

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::http::{RawResponse, post, request};
use gateway_conformance::{GatewayCommand, NO_HF, TestHome};
use gateway_fakes::hf::{FileOptions, HfConfig};
use gateway_fakes::llama;
use serde_json::{Value, json};

use super::tests::{
    FILE, MODEL, PROJECTOR, REPO, finish, library_row, models_dir, page, refusal, repo_dir, setup,
    start, wait_ended,
};

const Q8: &str = "Qwen/Qwen3-4B-GGUF:Q8_0";

fn remove(found: &Discovery, headers: &[&str], body: &Value) -> RawResponse {
    post(
        found.port,
        "/admin/library/remove",
        headers,
        &body.to_string(),
    )
    .unwrap()
}

fn preview(found: &Discovery, headers: &[&str], body: &Value) -> RawResponse {
    post(
        found.port,
        "/admin/library/remove-preview",
        headers,
        &body.to_string(),
    )
    .unwrap()
}

/// Downloads `source` through the Gateway and waits until it is done.
fn download(found: &Discovery, source: &str) {
    let answer = start(found, &[&found.bearer()], &json!({ "source": source }));
    assert_eq!(answer.status, 202, "{}", answer.text());
    let id = answer.json().unwrap()["id"].as_u64().unwrap();
    assert_eq!(wait_ended(found, id)["status"], "done");
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).unwrap().len()
}

/// Makes `link` lead to the folder `target`, as a junction (no special
/// right needed) on Windows.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "mklink /J failed");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn c8_5_s19_24_s19_25_s19_28_a_version_goes_with_its_record_and_the_shared_projector_stays() {
    let setup = setup("s19_24_remove_versions", 300, &HfConfig::default(), "");
    let found = &setup.found;
    let page = page(found);
    let cookie: Vec<&str> = page.iter().map(String::as_str).collect();
    download(found, MODEL);
    download(found, Q8);
    let repo = repo_dir(&setup.home, REPO);
    let q8_record = repo.join(".runvil-Q8_0.json");
    let promised = 800 + size(&q8_record);

    let answer = preview(
        found,
        &cookie,
        &json!({"repo": "qwen/QWEN3-4B-GGUF", "version": "q8_0"}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap(),
        json!({"repo": "qwen/QWEN3-4B-GGUF", "version": "q8_0", "freed_bytes": promised})
    );
    let answer = remove(found, &cookie, &json!({ "model": Q8 }));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap(),
        json!({"removed": Q8, "freed_bytes": promised})
    );
    assert!(!repo.join("Qwen3-4B-Q8_0.gguf").exists());
    assert!(!q8_record.exists());
    assert!(repo.join(PROJECTOR).exists(), "the other version uses it");
    assert!(repo.join(FILE).exists());
    assert!(library_row(found, Q8).is_none());
    assert!(library_row(found, MODEL).is_some());

    // A loaded version is unloaded first, then removed with the projector.
    let body = json!({ "model": MODEL }).to_string();
    let loaded = post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(loaded.status, 200, "{}", loaded.text());
    assert_eq!(library_row(found, MODEL).unwrap()["loaded"], true);
    let record = repo.join(".runvil-Q4_K_M.json");
    let freed = size(&repo.join(FILE)) + size(&repo.join(PROJECTOR)) + size(&record);
    let answer = remove(found, &[&found.bearer()], &json!({ "model": MODEL }));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap(),
        json!({"removed": MODEL, "freed_bytes": freed})
    );
    assert!(!repo.join(FILE).exists() && !repo.join(PROJECTOR).exists());
    assert!(!record.exists());
    assert!(repo.is_dir(), "empty folders are left");
    assert!(library_row(found, MODEL).is_none());
    let models = request(found.port, "GET", "/v1/models", &[&found.bearer()]).unwrap();
    assert!(!models.text().contains("Qwen3-4B"), "{}", models.text());
    let answer = preview(
        found,
        &[&found.bearer()],
        &json!({"repo": REPO, "version": " "}),
    );
    assert_eq!(
        answer.json().unwrap(),
        json!({"repo": REPO, "version": null, "freed_bytes": 0})
    );
    finish(setup);
}

#[test]
fn s19_24_s19_26_s19_28_refusals_delete_nothing() {
    let home = TestHome::new("s19_26_remove_refusals").unwrap();
    let models = models_dir(&home);
    // A file the settings name by its path, inside the models folder.
    let mine = models.join("hand").join("Mine-Q4_K_M.gguf");
    fs::create_dir_all(mine.parent().unwrap()).unwrap();
    fs::write(&mine, b"mine").unwrap();
    let settings = settings_path(&home);
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"remove-test-key\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n\n\
             [[local_model]]\nname = \"Mine\"\nsource = '{}'\n\n\
             [[local_model]]\nname = \"Qwen3-4B\"\nsource = \"{MODEL}\"\n\n\
             [[profile]]\nname = \"default\"\nmodels = []\n",
            mine.display()
        ),
    )
    .unwrap();
    gateway_conformance::select_profile(&settings, "default").unwrap();
    // A version whose folder leads outside the models folder.
    let elsewhere = home.root().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("Linked-Q8_0.gguf"), b"not yours").unwrap();
    let record = json!({"model": [{"path": "Linked-Q8_0.gguf", "size": 9, "sha256": null}], "mmproj": null, "helpers": []});
    fs::write(elsewhere.join(".runvil-Q8_0.json"), record.to_string()).unwrap();
    fs::create_dir_all(models.join("acme")).unwrap();
    link_folder(&elsewhere, &models.join("acme").join("Linked-GGUF"));
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let found = &found;
    let key = found.bearer();
    // A linked repo folder is never entered (22c review), so that version
    // is not listed at all.
    assert!(library_row(found, "acme/Linked-GGUF:Q8_0").is_none());

    let expect = |body: &str, status: u16, code: &str, message: &str| {
        let answer = post(found.port, "/admin/library/remove", &[&key], body).unwrap();
        assert_eq!(
            refusal(&answer),
            (status, code.to_owned(), message.to_owned()),
            "{body}"
        );
    };
    expect(
        "{\"model\": \"nobody\"}",
        404,
        "model_not_found",
        "The model 'nobody' does not exist.",
    );
    expect(
        "{\"model\": \"Qwen3-4B\"}",
        409,
        "not_on_disk",
        "'Qwen3-4B' has no files on disk",
    );
    expect(
        "{\"model\": \"Mine\"}",
        409,
        "not_removable",
        "'Mine' was not removed: it is a file you set in gateway.toml; the Gateway does not delete it",
    );
    expect(
        "{\"model\": \"acme/Linked-GGUF:Q8_0\"}",
        404,
        "model_not_found",
        "The model 'acme/Linked-GGUF:Q8_0' does not exist.",
    );
    for body in ["[1]", "{}", "{\"model\": 1}", "not json"] {
        let answer = post(found.port, "/admin/library/remove", &[&key], body).unwrap();
        let (status, code, _) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (400, "malformed_request"),
            "{body}"
        );
    }
    let answer = preview(found, &[&key], &json!({"repo": "../x"}));
    assert_eq!(
        refusal(&answer),
        (
            400,
            "malformed_request".to_owned(),
            "Invalid repo: '../x'".to_owned()
        )
    );
    let answer = preview(found, &[&key], &json!({"repo": REPO, "version": "a/../b"}));
    assert_eq!(refusal(&answer).2, "Invalid version: 'a/../b'");
    let answer = preview(found, &[&key], &json!({"repo": "acme/Linked-GGUF"}));
    assert_eq!(answer.json().unwrap()["freed_bytes"], 0);
    let answer = request(found.port, "GET", "/admin/library/remove", &[&key]).unwrap();
    assert_eq!(answer.status, 405);
    // Every file is still there.
    assert_eq!(fs::read(&mine).unwrap(), b"mine");
    assert_eq!(
        fs::read(elsewhere.join("Linked-Q8_0.gguf")).unwrap(),
        b"not yours"
    );
    assert!(elsewhere.join(".runvil-Q8_0.json").exists());
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s3_3_s19_24_s19_28_the_routes_take_the_key_or_the_page_s_own_cookie() {
    let setup = setup("s3_3_remove_access", 300, &HfConfig::default(), "");
    let found = &setup.found;
    download(found, MODEL);
    let [cookie, _] = page(found);
    let refused: [&[&str]; 4] = [
        &[],
        &["Authorization: Bearer wrong"],
        &[&cookie, "Sec-Fetch-Site: cross-site"],
        &[&cookie],
    ];
    for headers in refused {
        let answer = remove(found, headers, &json!({ "model": MODEL }));
        assert_eq!(answer.status, 401, "{headers:?}: {}", answer.text());
        let answer = preview(found, headers, &json!({ "repo": REPO }));
        assert_eq!(answer.status, 401, "{headers:?}");
    }
    assert!(
        repo_dir(&setup.home, REPO).join(FILE).exists(),
        "nothing deleted"
    );
    assert!(library_row(found, MODEL).is_some());
    let answer = preview(
        found,
        &[&cookie, "Sec-Fetch-Site: none"],
        &json!({ "repo": REPO }),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    finish(setup);
}

#[test]
fn s19_24_s10_28_a_model_answering_a_request_is_not_removed() {
    let setup = setup("s19_24_remove_busy", 300, &HfConfig::default(), "");
    let found = &setup.found;
    let key = found.bearer();
    download(found, MODEL);
    let state = setup.home.root().join("llama-state");
    let control = llama::Control::every_start(llama::Start {
        reply: llama::Reply {
            hold: Some(llama::Hold::BeforeHeaders),
            ..llama::Reply::default()
        },
        ..llama::Start::default()
    });
    llama::write_control(&state, &control).unwrap();
    let body = json!({ "model": MODEL }).to_string();
    let loaded = post(found.port, "/admin/load-model", &[&key], &body).unwrap();
    assert_eq!(loaded.status, 200, "{}", loaded.text());
    let caller = found.clone();
    let chat = thread::spawn(move || {
        let body = json!({
            "model": MODEL,
            "messages": [{"role": "user", "content": "hi"}]
        })
        .to_string();
        post(
            caller.port,
            "/v1/chat/completions",
            &[&caller.bearer()],
            &body,
        )
        .unwrap()
        .status
    });
    let started = Instant::now();
    while !llama::requests(&state)
        .unwrap_or_default()
        .iter()
        .any(|request| request.path() == "/v1/chat/completions")
    {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "no chat reached the model server"
        );
        thread::sleep(Duration::from_millis(50));
    }
    let answer = remove(found, &[&key], &json!({ "model": MODEL }));
    assert_eq!(
        refusal(&answer),
        (
            409,
            "model_busy".to_owned(),
            format!("`{MODEL}` is answering 1 request(s); wait, or unload with force")
        )
    );
    let repo = repo_dir(&setup.home, REPO);
    assert!(repo.join(FILE).exists() && repo.join(PROJECTOR).exists());
    assert_eq!(
        library_row(found, MODEL).unwrap()["loaded"],
        true,
        "not even unloaded"
    );
    llama::release(&state).unwrap();
    assert_eq!(chat.join().unwrap(), 200);
    let started = Instant::now();
    loop {
        let answer = remove(found, &[&key], &json!({ "model": MODEL }));
        if answer.status != 409 {
            assert_eq!(answer.status, 200, "{}", answer.text());
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{}",
            answer.text()
        );
        thread::sleep(Duration::from_millis(50));
    }
    assert!(!repo.join(FILE).exists());
    finish(setup);
}

#[cfg(windows)]
#[test]
fn s19_24_a_deletion_that_fails_answers_500_model_remove_error() {
    use std::os::windows::fs::OpenOptionsExt;

    /// Windows' `FILE_SHARE_READ`: others may read, not delete.
    const FILE_SHARE_READ: u32 = 1;

    let setup = setup("s19_24_remove_fails", 300, &HfConfig::default(), "");
    let found = &setup.found;
    download(found, MODEL);
    let repo = repo_dir(&setup.home, REPO);
    // Another program holds the model file open and lets nobody delete it.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(repo.join(FILE))
        .unwrap();
    for (headers, paths) in [(vec![found.bearer()], false), (page(found).to_vec(), true)] {
        let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
        let answer = remove(found, &headers, &json!({ "model": MODEL }));
        let body = answer.json().unwrap();
        assert_eq!(answer.status, 500, "{body}");
        assert_eq!(body["error"]["type"], "server_error");
        assert_eq!(body["error"]["code"], "model_remove_error");
        let message = body["error"]["message"].as_str().unwrap();
        let shown = if paths {
            repo.join(FILE).display().to_string()
        } else {
            "<path>".to_owned()
        };
        assert!(
            message
                .to_lowercase()
                .starts_with(&format!("could not delete {}: ", shown.to_lowercase())),
            "{message}"
        );
    }
    assert!(repo.join(PROJECTOR).exists() && repo.join(".runvil-Q4_K_M.json").exists());
    drop(held);
    let answer = remove(found, &[&found.bearer()], &json!({ "model": MODEL }));
    assert_eq!(answer.status, 200, "{}", answer.text());
    finish(setup);
}

#[test]
fn s19_24_a_repo_a_download_is_writing_is_not_removed() {
    let mut config = HfConfig::default();
    config.files.insert(
        format!("{REPO}/Qwen3-4B-Q8_0.gguf"),
        FileOptions {
            bytes_per_second: Some(100),
            ..FileOptions::default()
        },
    );
    let setup = setup("s19_24_remove_while_downloading", 300, &config, "");
    let found = &setup.found;
    let key = found.bearer();
    download(found, MODEL);
    // A download of another version, started by another program.
    let answer = start(found, &[&key], &json!({ "source": Q8 }));
    assert_eq!(answer.status, 202, "{}", answer.text());
    let id = answer.json().unwrap()["id"].as_u64().unwrap();
    let answer = remove(found, &[&key], &json!({ "model": MODEL }));
    assert_eq!(
        refusal(&answer),
        (
            409,
            "download_in_progress".to_owned(),
            format!(
                "'{MODEL}' was not removed: a download or load of '{REPO}' is in progress; wait for it to finish (or cancel it), then try again"
            )
        )
    );
    let repo = repo_dir(&setup.home, REPO);
    assert!(repo.join(FILE).exists() && repo.join(PROJECTOR).exists());
    let cancelled = request(
        found.port,
        "DELETE",
        &format!("/admin/downloads/{id}"),
        &[&key],
    )
    .unwrap();
    assert_eq!(cancelled.status, 200, "{}", cancelled.text());
    assert_eq!(wait_ended(found, id)["status"], "cancelled");
    let answer = remove(found, &[&key], &json!({ "model": MODEL }));
    assert_eq!(answer.status, 200, "{}", answer.text());
    finish(setup);
}
