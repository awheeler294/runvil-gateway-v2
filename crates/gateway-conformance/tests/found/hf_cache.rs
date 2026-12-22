//! Part 22b: the models in the Hugging Face cache are listed by
//! `GET /admin/library` and the cache is only ever read (S-19.6, S-19.14,
//! S-9.7, S-9.8). Each cache here is a stand-in made inside the test's own
//! folder ([`HfCache`]), reached through `HF_HUB_CACHE` or the default
//! `<home>/.cache/huggingface/hub` of the test's home; the real cache is
//! never named.

use std::path::Path;

use gateway_conformance::discovery::{Discovery, start_live};
use gateway_conformance::http::{post, request};
use gateway_conformance::{GatewayCommand, TestHome};
use gateway_fakes::apps::{HfCache, Untouched};
use serde_json::{Value, json};

/// The sign-in cookie `/auth` sets, with the page's own `Sec-Fetch-Site`.
fn page(found: &Discovery) -> [String; 2] {
    let path = format!("/auth?key={}", found.api_key);
    let answer = request(found.port, "GET", &path, &[]).unwrap();
    assert_eq!(answer.status, 302);
    let set = answer.header("set-cookie").unwrap();
    [
        format!("Cookie: {}", set.split(';').next().unwrap()),
        "Sec-Fetch-Site: same-origin".to_owned(),
    ]
}

/// `GET /admin/library`'s rows, with `headers`.
fn library(found: &Discovery, headers: &[&str]) -> Vec<Value> {
    let answer = request(found.port, "GET", "/admin/library", headers).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()["models"].as_array().unwrap().clone()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[test]
fn s19_6_s19_14_cache_models_listed_read_only() {
    let home = TestHome::new("s19_6_s19_14_cache_models_listed_read_only").unwrap();
    let cache = HfCache::new(&home.root().join("hf-cache")).unwrap();
    let snapshot = cache
        .add(
            "acme/Tiny-GGUF",
            "1111",
            &[
                ("Tiny-Q4_K_M.gguf", b"four".as_slice()),
                ("Tiny-Q8_0.gguf", b"eight!!!"),
                ("mmproj-Tiny-f16.gguf", b"ey"),
                ("README.md", b"# Tiny"),
            ],
        )
        .unwrap();
    // Not models: a dataset, and a split model missing its second part.
    cache
        .add("acme/Data", "1", &[("Data-Q4_K_M.gguf", b"d")])
        .unwrap();
    std::fs::rename(
        cache.root().join("models--acme--Data"),
        cache.root().join("datasets--acme--Data"),
    )
    .unwrap();
    cache
        .add(
            "acme/Split-GGUF",
            "1",
            &[("Split-Q4_K_M-00001-of-00002.gguf", b"half")],
        )
        .unwrap();
    let before = Untouched::record(cache.root()).unwrap();
    let command = GatewayCommand::new(&home).env("HF_HUB_CACHE", cache.root());
    let (gateway, found) = start_live(&home, command).unwrap();
    let cookie = page(&found);
    let headers: Vec<&str> = cookie.iter().map(String::as_str).collect();
    let rows = library(&found, &headers);
    let projector = text(&snapshot.join("mmproj-Tiny-f16.gguf"));
    assert_eq!(
        rows,
        [
            json!({
                "name": "acme/Tiny-GGUF:Q4_K_M", "title": "Tiny-GGUF", "author": "acme",
                "quant": "Q4_K_M", "repo": null, "downloaded": true, "size_bytes": 6,
                "location": "hf_cache", "removable": false,
                "files": [text(&snapshot.join("Tiny-Q4_K_M.gguf")), projector],
                "added_by": "hf_cache", "state": "unloaded", "error": null,
                "loaded": false, "reload_required": false, "memory_warning": null, "fit_retries": [], "cpu_fallback": null
            }),
            json!({
                "name": "acme/Tiny-GGUF:Q8_0", "title": "Tiny-GGUF", "author": "acme",
                "quant": "Q8_0", "repo": null, "downloaded": true, "size_bytes": 10,
                "location": "hf_cache", "removable": false,
                "files": [text(&snapshot.join("Tiny-Q8_0.gguf")), projector],
                "added_by": "hf_cache", "state": "unloaded", "error": null,
                "loaded": false, "reload_required": false, "memory_warning": null, "fit_retries": [], "cpu_fallback": null
            }),
        ]
    );
    // With the key: no paths.
    let keyed = library(&found, &[&found.bearer()]);
    assert_eq!(keyed[0]["files"], json!(["", ""]));
    // Remove from disk refuses it and deletes nothing.
    let body = json!({"model": "acme/Tiny-GGUF:Q8_0"}).to_string();
    let answer = post(found.port, "/admin/library/remove", &headers, &body).unwrap();
    assert_eq!(answer.status, 409, "{}", answer.text());
    let error = answer.json().unwrap()["error"].clone();
    assert_eq!(error["code"], "not_removable");
    assert_eq!(
        error["message"],
        "'acme/Tiny-GGUF:Q8_0' was not removed: it is stored in the Hugging Face cache, outside the Gateway's models folder; it is not removed here"
    );
    assert_eq!(library(&found, &headers).len(), 2);
    gateway.kill().unwrap();
    before.check(cache.root()).unwrap();
    home.remove().unwrap();
}

#[test]
fn s9_8_cache_versions_are_named_org_repo_quant() {
    let home = TestHome::new("s9_8_cache_versions_are_named_org_repo_quant").unwrap();
    // The default cache of the test's home (S-2.17), the repo spelled as
    // its folder spells it.
    let root = home.home().join(".cache").join("huggingface").join("hub");
    let cache = HfCache::new(&root).unwrap();
    cache
        .add(
            "Acme/MiXed-GGUF",
            "1",
            &[
                ("MiXed-Q8_0.gguf", b"eight".as_slice()),
                ("sub/MiXed-UD-Q4_K_XL.gguf", b"four"),
            ],
        )
        .unwrap();
    let before = Untouched::record(cache.root()).unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let names: Vec<Value> = library(&found, &[&found.bearer()])
        .iter()
        .map(|row| row["name"].clone())
        .collect();
    assert_eq!(
        names,
        [
            json!("Acme/MiXed-GGUF:Q8_0"),
            json!("Acme/MiXed-GGUF:UD-Q4_K_XL")
        ]
    );
    // Its details are found by that name.
    let answer = request(
        found.port,
        "GET",
        "/admin/model-info?model=Acme/MiXed-GGUF:Q8_0",
        &[&found.bearer()],
    )
    .unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["quant"], "Q8_0");
    gateway.kill().unwrap();
    before.check(cache.root()).unwrap();
    home.remove().unwrap();
}

#[test]
fn s2_20_a_models_folder_inside_the_cache_stops_start_up() {
    use gateway_conformance::NO_HF;
    use gateway_conformance::discovery::{discovery_path, log_path, settings_path};
    let home = TestHome::new("s2_20_a_models_folder_inside_the_cache_stops_start_up").unwrap();
    let cache = HfCache::new(&home.root().join("hf-cache")).unwrap();
    cache
        .add(
            "acme/Tiny-GGUF",
            "1",
            &[("Tiny-Q8_0.gguf", b"eight".as_slice())],
        )
        .unwrap();
    let before = Untouched::record(cache.root()).unwrap();
    let settings = settings_path(&home);
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let models = cache.root().join("models");
    let written = models.display().to_string().replace('\\', "/");
    std::fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\napi_key = \"overlap-key\"\n\n[local]\nmodel_storage_dir = \"{written}\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n"
        ),
    )
    .unwrap();
    let finished = GatewayCommand::new(&home)
        .env("HF_HUB_CACHE", cache.root())
        .run(std::time::Duration::from_secs(30))
        .unwrap();
    assert!(!finished.status.success());
    let log = std::fs::read_to_string(log_path(&home)).unwrap();
    assert!(
        log.contains(&format!(
            "local.model_storage_dir ({}) and the Hugging Face cache ({}) overlap; the Gateway deletes files in its own folders, so they must be separate folders",
            models.display(),
            cache.root().display()
        )),
        "{log}"
    );
    assert!(!discovery_path(&home).exists());
    before.check(cache.root()).unwrap();
    home.remove().unwrap();
}
