use std::path::Path;
use std::sync::Arc;

use super::{Named, Source, Target};
use crate::library::Library;
use crate::library::found::tests::download;
use crate::library::gguf::tests::{Builder, qwen3};
use crate::llama::models::Models;
use crate::llama::scratch::Scratch;
use crate::settings::{LocalModel, Written};

fn entry(name: &str, source: &str) -> LocalModel {
    LocalModel {
        name: name.to_owned(),
        source: source.to_owned(),
        context: Some(4096),
        thinking: None,
        cache_type_k: None,
        cache_type_v: None,
    }
}

fn library(models_dir: &Path, entries: Vec<LocalModel>) -> Arc<Library> {
    let names: Vec<String> = entries.iter().map(|model| model.name.clone()).collect();
    let models = Models::new(names, 0);
    Arc::new(Library::new(models_dir.to_path_buf(), entries, models).unwrap())
}

async fn target(library: &Arc<Library>, given: Option<&str>) -> Option<Target> {
    match Arc::clone(library).target(given).await.unwrap() {
        Named::Model(target) => Some(*target),
        Named::NotFound | Named::NotOne => None,
    }
}

#[tokio::test]
async fn s11_4_s10_5_a_download_loads_with_32768_tokens_or_its_own_smaller_maximum_at_8_bits() {
    let scratch = Scratch::new("target-download");
    let models_dir = scratch.join("models");
    let big = qwen3().bytes();
    let small = Builder::new()
        .string("general.architecture", "qwen3")
        .u32("qwen3.context_length", 8192)
        .bytes();
    download(
        &models_dir,
        ("acme", "Big-GGUF", "Q4_K_M"),
        &[("Big-Q4_K_M.gguf", &big)],
        Some(("mmproj-f16.gguf", b"eyes")),
        true,
    );
    download(
        &models_dir,
        ("acme", "Small-GGUF", "Q8_0"),
        &[("Small-Q8_0.gguf", &small)],
        None,
        true,
    );
    download(
        &models_dir,
        ("acme", "Junk-GGUF", "Q8_0"),
        &[("Junk-Q8_0.gguf", b"not a header")],
        None,
        true,
    );
    let library = library(&models_dir, Vec::new());
    let eight_bits = Some(Written::Text("q8_0".to_owned()));

    let big = target(&library, Some("acme/Big-GGUF:Q4_K_M"))
        .await
        .unwrap();
    assert_eq!(big.model.context, Some(32_768));
    assert_eq!(big.model.cache_type_k, eight_bits);
    assert_eq!(big.model.cache_type_v, eight_bits);
    assert_eq!(big.model.name, "acme/Big-GGUF:Q4_K_M");
    assert_eq!(big.source, Source::File);
    let repo = models_dir.join("acme").join("Big-GGUF");
    assert_eq!(big.file, Some(repo.join("Big-Q4_K_M.gguf")));
    assert_eq!(big.projector, Some(repo.join("mmproj-f16.gguf")));

    let small = target(&library, Some("acme/Small-GGUF:Q8_0"))
        .await
        .unwrap();
    assert_eq!(small.model.context, Some(8192));
    assert_eq!(small.projector, None);
    // Below 32,768: the note of S-11.4 (D-122) goes with the load.
    assert_eq!(small.own_limit, Some(8192));
    assert_eq!(big.own_limit, None);
    let junk = target(&library, Some("acme/Junk-GGUF:Q8_0")).await.unwrap();
    assert_eq!(
        junk.model.context, None,
        "an unknown maximum: the model server's own (OVERNIGHT-DECISIONS.md)"
    );
    assert_eq!(junk.own_limit, None);
    assert!(
        target(&library, Some("acme/None-GGUF:Q8_0"))
            .await
            .is_none()
    );
    assert!(matches!(
        Arc::clone(&library).target(None).await.unwrap(),
        Named::NotOne
    ));
}

#[tokio::test]
async fn s3_11_s9_10_s9_11_a_load_route_finds_a_model_by_name_code_or_public_name() {
    let scratch = Scratch::new("target-names");
    let models_dir = scratch.join("models");
    let file = scratch.join("Plain-Q4.gguf");
    std::fs::write(&file, b"GGUF").unwrap();
    let located = file.to_string_lossy().into_owned();
    let library = library(
        &models_dir,
        vec![
            entry(&located, &located),
            entry("hub", "Qwen/Qwen3-4B-GGUF:Q4_K_M"),
        ],
    );
    let code = library.shown(&located, false);
    assert!(code.starts_with("loc:"), "{code}");
    assert_eq!(library.shown(&located, true), located);
    assert_eq!(library.shown("hub", false), "hub");

    for given in [located.as_str(), code.as_str(), "Plain-Q4"] {
        let found = target(&library, Some(given)).await.unwrap();
        assert_eq!(found.name, located, "{given}");
        assert_eq!(found.source, Source::File);
        assert_eq!(found.file, Some(file.clone()));
        assert_eq!(found.model.context, Some(4096), "its entry, as written");
        assert_eq!(found.own_limit, None, "a settings entry gets no note");
    }
    let hub = target(&library, Some("hub")).await.unwrap();
    assert_eq!(
        hub.source,
        Source::Hub("Qwen/Qwen3-4B-GGUF:Q4_K_M".to_owned())
    );
    assert_eq!(hub.file, None, "not downloaded");
    assert!(target(&library, Some("loc:0000")).await.is_none());

    let one = library_with_one(&models_dir);
    assert_eq!(target(&one, None).await.unwrap().name, "only");
}

fn library_with_one(models_dir: &Path) -> Arc<Library> {
    library(
        models_dir,
        vec![entry("only", "https://example.com/m.gguf")],
    )
}
