//! Part 22c: a model found on disk loads from where it was found (S-19.4):
//! a version in the Hugging Face cache loads from the cache's own files,
//! without asking Hugging Face (the fake one records
//! every request) and without changing the cache (a stand-in, checked
//! untouched). The fake llama-server records its command line.

use std::fs;

use gateway_conformance::discovery::{settings_path, start_live};
use gateway_conformance::http::post;
use gateway_conformance::{GatewayCommand, TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::apps::{HfCache, Untouched};
use gateway_fakes::hf::{self, HfConfig};
use gateway_fakes::llama;
use gateway_fakes::record;
use serde_json::json;

#[test]
fn s19_4_a_cache_model_loads_from_the_cache_without_fetching() {
    let home = TestHome::new("s19_4_a_cache_model_loads_from_the_cache").unwrap();
    let cache = HfCache::new(&home.root().join("hf-cache")).unwrap();
    let snapshot = cache
        .add(
            "acme/Eyes-GGUF",
            "1",
            &[
                ("Eyes-Q8_0.gguf", b"eight bytes".as_slice()),
                ("mmproj-Eyes-f16.gguf", b"eyes"),
            ],
        )
        .unwrap();
    let before = Untouched::record(cache.root()).unwrap();
    // A fake Hugging Face serving nothing: any request would be recorded.
    let hf_root = home.root().join("hf");
    fs::create_dir_all(&hf_root).unwrap();
    hf::write_config(&hf_root, &HfConfig::default()).unwrap();
    let hf = FakeServer::start(&fake_exe("fake-hf").unwrap(), &hf_root).unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"found-loads-key\"\n\n\
             [hf]\nbase_url = \"{}\"\n\n[[profile]]\nname = \"default\"\nmodels = []\n",
            hf.url()
        ),
    )
    .unwrap();
    gateway_conformance::select_profile(&settings, "default").unwrap();
    let bin = home.root().join("llama-bin");
    let state = home.root().join("llama-state");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&state).unwrap();
    let program = llama::install(&fake_exe("fake-llama-server").unwrap(), &bin, &state).unwrap();
    let command = GatewayCommand::new(&home)
        .env("RUNVIL_LLAMA_SERVER", program)
        .env("HF_HUB_CACHE", cache.root());
    let (gateway, found) = start_live(&home, command).unwrap();
    let body = json!({"model": "acme/Eyes-GGUF:Q8_0"}).to_string();
    let answer = post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["status"], "loaded");
    let started: Vec<_> = llama::runs(&state)
        .unwrap()
        .into_iter()
        .filter(|run| run.start.is_some())
        .collect();
    assert_eq!(started.len(), 1, "{started:?}");
    let args = &started[0].args;
    let file = snapshot.join("Eyes-Q8_0.gguf");
    assert_eq!(args.model.as_deref(), Some(file.to_string_lossy().as_ref()));
    // The projector is handed to the model server with S-14 (not built);
    // the load already counts it (its row lists it).
    assert!(
        record::requests(&hf_root).unwrap().is_empty(),
        "Hugging Face was asked"
    );
    gateway.kill().unwrap();
    hf.stop().unwrap();
    before.check(cache.root()).unwrap();
    home.remove().unwrap();
}
