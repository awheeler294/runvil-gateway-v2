//! Part 22c: files put into the models folder by hand (S-19.8, S-19.14),
//! hidden models (S-19.5) and the default Hugging Face cache when another
//! is set (S-19.40), seen through `GET /admin/library`. Every folder is made
//! inside the test's own folder; the caches are stand-ins ([`HfCache`]),
//! checked untouched at the end.

use std::fs;
use std::path::Path;

use gateway_conformance::discovery::{Discovery, start_live};
use gateway_conformance::http::request;
use gateway_conformance::{GatewayCommand, TestHome};
use gateway_fakes::apps::{HfCache, Untouched};
use serde_json::{Value, json};

/// The sign-in cookie `/auth` sets, with the page's own `Sec-Fetch-Site`.
pub(super) fn page(found: &Discovery) -> [String; 2] {
    let path = format!("/auth?key={}", found.api_key);
    let answer = request(found.port, "GET", &path, &[]).unwrap();
    assert_eq!(answer.status, 302);
    let set = answer.header("set-cookie").unwrap();
    [
        format!("Cookie: {}", set.split(';').next().unwrap()),
        "Sec-Fetch-Site: same-origin".to_owned(),
    ]
}

/// `GET /admin/library`'s rows, seen with the sign-in cookie (paths shown).
pub(super) fn library(found: &Discovery) -> Vec<Value> {
    let cookie = page(found);
    let headers: Vec<&str> = cookie.iter().map(String::as_str).collect();
    let answer = request(found.port, "GET", "/admin/library", &headers).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()["models"].as_array().unwrap().clone()
}

fn names(rows: &[Value]) -> Vec<String> {
    rows.iter()
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The test home's models folder, made.
fn models_dir(home: &TestHome) -> std::path::PathBuf {
    let models = home.home().join(".runvil").join("models");
    fs::create_dir_all(&models).unwrap();
    models
}

#[test]
fn s19_8_s19_14_a_file_put_in_the_models_folder_is_listed_by_its_path() {
    let home = TestHome::new("s19_8_a_file_put_in_the_models_folder").unwrap();
    let models = models_dir(&home);
    let file = models.join("Hand Put-Q4_K_M.gguf");
    fs::write(&file, b"hand").unwrap();
    let in_folder = models.join("mine").join("Other.gguf");
    fs::create_dir_all(in_folder.parent().unwrap()).unwrap();
    fs::write(&in_folder, b"other").unwrap();
    // Two levels down is an `<org>/<repo>` folder: a download without a
    // record (S-19.7), listed first by its repo, never by its path.
    let deep = models.join("mine").join("deeper").join("Deep-Q4_K_M.gguf");
    fs::create_dir_all(deep.parent().unwrap()).unwrap();
    fs::write(&deep, b"deep").unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let rows = library(&found);
    assert_eq!(
        names(&rows),
        [
            "mine/deeper:Q4_K_M".to_owned(),
            text(&file),
            text(&in_folder)
        ]
    );
    assert_eq!(rows[0]["added_by"], "download");
    assert_eq!(rows[0]["repo"], "mine/deeper:Q4_K_M");
    assert_eq!(
        rows[1],
        json!({
            "name": text(&file), "title": "Hand Put-Q4_K_M", "author": "local file",
            "quant": "GGUF", "repo": null, "downloaded": true, "size_bytes": 4,
            "location": "gateway", "removable": true, "files": [text(&file)],
            "added_by": "models_folder", "state": "unloaded", "error": null,
            "loaded": false, "reload_required": false, "memory_warning": null, "fit_retries": [], "cpu_fallback": null
        })
    );
    // With the key: its location code, no path (S-3.9).
    let keyed = request(found.port, "GET", "/admin/library", &[&found.bearer()]).unwrap();
    let keyed = keyed.json().unwrap()["models"][1].clone();
    assert!(
        keyed["name"].as_str().unwrap().starts_with("loc:"),
        "{keyed}"
    );
    assert_eq!(keyed["files"], json!([""]));
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s19_5_llama_cpp_test_models_are_not_listed() {
    let home = TestHome::new("s19_5_llama_cpp_test_models").unwrap();
    let models = models_dir(&home);
    fs::write(models.join("stories260k.gguf"), b"tiny").unwrap();
    fs::write(models.join("Kept-Q8_0.gguf"), b"kept").unwrap();
    let cache = HfCache::new(&home.root().join("hf-cache")).unwrap();
    cache
        .add(
            "ggml-org/models",
            "1",
            &[("tinyllamas/stories15M-q4_0.gguf", b"t".as_slice())],
        )
        .unwrap();
    cache
        .add(
            "acme/Chat-GGUF",
            "1",
            &[("Chat-Q8_0.gguf", b"c".as_slice())],
        )
        .unwrap();
    let before = Untouched::record(cache.root()).unwrap();
    let command = GatewayCommand::new(&home).env("HF_HUB_CACHE", cache.root());
    let (gateway, found) = start_live(&home, command).unwrap();
    assert_eq!(
        names(&library(&found)),
        [
            text(&models.join("Kept-Q8_0.gguf")),
            "acme/Chat-GGUF:Q8_0".to_owned()
        ]
    );
    gateway.kill().unwrap();
    before.check(cache.root()).unwrap();
    home.remove().unwrap();
}

#[test]
fn s19_40_the_default_cache_is_listed_when_another_is_set() {
    let home = TestHome::new("s19_40_the_default_cache_is_listed").unwrap();
    let set = HfCache::new(&home.root().join("hf-cache")).unwrap();
    set.add(
        "acme/Now-GGUF",
        "1",
        &[("Now-Q8_0.gguf", b"now".as_slice())],
    )
    .unwrap();
    let default_root = home.home().join(".cache").join("huggingface").join("hub");
    let default = HfCache::new(&default_root).unwrap();
    default
        .add(
            "acme/Before-GGUF",
            "1",
            &[("Before-Q4_K_M.gguf", b"before".as_slice())],
        )
        .unwrap();
    let before_set = Untouched::record(set.root()).unwrap();
    let before_default = Untouched::record(default.root()).unwrap();
    let command = GatewayCommand::new(&home).env("HF_HUB_CACHE", set.root());
    let (gateway, found) = start_live(&home, command).unwrap();
    let rows = library(&found);
    assert_eq!(
        names(&rows),
        ["acme/Now-GGUF:Q8_0", "acme/Before-GGUF:Q4_K_M"],
        "the cache in use first"
    );
    assert_eq!(rows[1]["location"], "hf_cache");
    assert_eq!(rows[1]["removable"], false);
    assert!(
        rows[1]["files"][0]
            .as_str()
            .unwrap()
            .starts_with(&text(&default_root))
    );
    gateway.kill().unwrap();
    before_set.check(set.root()).unwrap();
    before_default.check(default.root()).unwrap();
    home.remove().unwrap();
}
