//! Part 22g: a model's path, `GET /admin/model-path` (S-19.29, S-19.30),
//! and "Show in Explorer", `POST /admin/reveal` (S-19.31, S-19.32). A test
//! build never starts the file manager: it writes the command line it would
//! start to `test-revealed.txt` in the test home's `.runvil` folder, which
//! these tests read. Every model is made inside the test's own folder.

use std::fs;
use std::path::{Path, PathBuf};

use gateway_conformance::discovery::{Discovery, start_live};
use gateway_conformance::http::{RawResponse, post, request};
use gateway_conformance::{GatewayCommand, TestHome};
use serde_json::{Value, json};

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A download without a record (S-19.7), `mine/deeper:Q4_K_M`, in the
/// test home's models folder: the repo's folder and its file.
fn deep_model(home: &TestHome) -> (PathBuf, PathBuf) {
    let repo = home
        .home()
        .join(".runvil")
        .join("models")
        .join("mine")
        .join("deeper");
    fs::create_dir_all(&repo).unwrap();
    let file = repo.join("Deep-Q4_K_M.gguf");
    fs::write(&file, b"deep").unwrap();
    (repo, file)
}

/// `GET /admin/model-path?model=<model>` with the key.
fn model_path(found: &Discovery, model: &str) -> RawResponse {
    let path = format!("/admin/model-path?model={model}");
    request(found.port, "GET", &path, &[&found.bearer()]).unwrap()
}

/// `POST /admin/reveal` with the key and `body`.
fn reveal(found: &Discovery, body: &Value) -> RawResponse {
    let headers = [found.bearer(), "Content-Type: application/json".to_owned()];
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    post(found.port, "/admin/reveal", &headers, &body.to_string()).unwrap()
}

/// The record a test build keeps of the file manager it would start.
fn revealed(home: &TestHome) -> PathBuf {
    home.home().join(".runvil").join("test-revealed.txt")
}

/// The command line a test build records for showing `file` selected.
fn selected(file: &Path) -> String {
    if cfg!(windows) {
        // Explorer by its full path in the Windows folder (the tests
        // compare with letter case ignored).
        let root = std::env::var_os("SystemRoot").unwrap();
        let explorer = Path::new(&root).join("explorer.exe");
        format!("{}\t/select,\"{}\"\n", text(&explorer), text(file))
    } else if cfg!(target_os = "macos") {
        format!("open\t-R\t{}\n", text(file))
    } else {
        format!("xdg-open\t{}\n", text(file.parent().unwrap()))
    }
}

fn error(answer: &RawResponse) -> Value {
    answer.json().unwrap()["error"].clone()
}

#[test]
fn s19_30_path_of_repo_and_version() {
    let home = TestHome::new("s19_30_path_of_repo_and_version").unwrap();
    let (repo, file) = deep_model(&home);
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    // Key holders see the path as it is (S-3.9).
    let answer = model_path(&found, "mine/deeper");
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap(),
        json!({"path": text(&repo), "folder": true})
    );
    let answer = model_path(&found, "mine/deeper:Q4_K_M");
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap(),
        json!({"path": text(&file), "folder": false})
    );
    assert!(!revealed(&home).exists());
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s19_30_not_found_texts() {
    let home = TestHome::new("s19_30_not_found_texts").unwrap();
    deep_model(&home);
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    for (model, status, code, message) in [
        (
            "mine/missing",
            404,
            "model_not_found",
            "Model not found on the computer",
        ),
        (
            "mine/deeper:Q8_0",
            404,
            "model_not_found",
            "Version Q8_0 not found on the computer for mine/deeper",
        ),
        ("a/b/c", 400, "malformed_request", "Invalid repo: 'a/b/c'"),
        ("", 400, "malformed_request", "Invalid repo: ''"),
    ] {
        let answer = model_path(&found, model);
        assert_eq!(answer.status, status, "{model}: {}", answer.text());
        assert_eq!(error(&answer)["code"], code, "{model}");
        assert_eq!(error(&answer)["message"], message, "{model}");
    }
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s19_31_reveal_by_repo_records_the_command_and_opens_nothing() {
    let home = TestHome::new("s19_31_reveal_by_repo_records_the_command").unwrap();
    let (_, file) = deep_model(&home);
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let answer = reveal(&found, &json!({"model": "mine/deeper:Q4_K_M"}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap(), json!({"path": text(&file)}));
    assert_eq!(
        fs::read_to_string(revealed(&home)).unwrap().to_lowercase(),
        selected(&file).to_lowercase()
    );
    let answer = reveal(&found, &json!({"model": "mine/missing"}));
    assert_eq!(answer.status, 404);
    assert_eq!(error(&answer)["code"], "reveal_path_not_found");
    assert_eq!(error(&answer)["message"], "Model not found on the computer");
    let answer = reveal(&found, &json!({}));
    assert_eq!(answer.status, 400);
    assert_eq!(error(&answer)["message"], "path or model is required");
    // Only the first reveal was recorded.
    assert_eq!(
        fs::read_to_string(revealed(&home)).unwrap().to_lowercase(),
        selected(&file).to_lowercase()
    );
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s19_31_reveal_by_file_for_an_lm_studio_model() {
    let home = TestHome::new("s19_31_reveal_by_file_for_an_lm_studio_model").unwrap();
    let lmstudio = home.home().join(".lmstudio");
    let models = lmstudio.join("models");
    fs::create_dir_all(models.join("pub")).unwrap();
    let file = models.join("pub").join("Usual.gguf");
    fs::write(&file, b"usual").unwrap();
    let escaped = serde_json::to_string(&text(&models)).unwrap();
    fs::write(
        lmstudio.join("settings.json"),
        format!("{{\"downloadsFolder\": {escaped}}}"),
    )
    .unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let answer = reveal(&found, &json!({"path": text(&file)}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap(), json!({"path": text(&file)}));
    assert_eq!(
        fs::read_to_string(revealed(&home)).unwrap().to_lowercase(),
        selected(&file).to_lowercase()
    );
    // A file no listed model runs from is not opened.
    let other = models.join("pub").join("notes.txt");
    let answer = reveal(&found, &json!({"path": text(&other)}));
    assert_eq!(answer.status, 404, "{}", answer.text());
    assert_eq!(error(&answer)["code"], "reveal_path_not_found");
    assert_eq!(
        fs::read_to_string(revealed(&home)).unwrap().to_lowercase(),
        selected(&file).to_lowercase()
    );
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s19_31_network_path_is_403_not_revealable() {
    let home = TestHome::new("s19_31_network_path_is_403_not_revealable").unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    // Named as text only: nothing ever contacts the computer it names.
    let paths = if cfg!(windows) {
        vec![
            r"\\server\share\m.gguf",
            "//server/share/m.gguf",
            r"\??\C:\m.gguf",
        ]
    } else {
        Vec::new()
    };
    for path in paths {
        let answer = reveal(&found, &json!({"path": path}));
        assert_eq!(answer.status, 403, "{path}: {}", answer.text());
        let error = error(&answer);
        assert_eq!(error["type"], "authentication_error");
        assert_eq!(error["code"], "not_revealable");
        assert_eq!(
            error["message"],
            "A network or device path can't be opened: only files on this computer's drives may be (Windows would contact the computer it names)."
        );
    }
    assert!(!revealed(&home).exists());
    gateway.kill().unwrap();
    home.remove().unwrap();
}
