//! Asking `GET /admin/model-info` about a Hugging Face repo that is not on
//! the computer (S-9.18, S-9.17), from outside, against the fake Hugging
//! Face only: what its file list and model page say, failures read as
//! `false`, whose token each lookup carries (S-17.5, S-3.8) and that it
//! never reaches the log (S-3.15), a refused token read again without it
//! (S-17.6), the model page's 15 seconds beside the file list, and that a
//! repo with a quant on the computer is answered from it, asking nothing.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{log_path, settings_path};
use gateway_conformance::http::RawConnection;
use gateway_fakes::hf::{self, HfConfig, ModelDetails};
use serde_json::{Value, json};

use super::tests::{OWNER_TOKEN, REPO, Setup, cookie, finish, get, hf_root, refusal, sent, setup};

const SITE: &str = "Sec-Fetch-Site: same-origin";

/// The details `model` gets with `headers`, which must be 200.
fn details(setup: &Setup, model: &str, headers: &[&str]) -> Value {
    let path = format!("/admin/model-info?model={model}");
    let answer = get(&setup.found, &path, headers);
    assert_eq!(answer.status, 200, "{model}: {}", answer.text());
    answer.json().unwrap()
}

/// Adds the repo `acme/Embed` (no GGUF file, an embedding model) to the
/// fake.
fn add_embedding_repo(setup: &Setup) {
    let root = hf_root(&setup.home);
    hf::add_file(&root, "acme/Embed", "model.safetensors", &[5; 10]).unwrap();
    let file = root.join(hf::CONFIG_FILE);
    let mut config: HfConfig = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    config.models.insert(
        "acme/Embed".to_owned(),
        ModelDetails {
            tags: vec!["sentence-transformers".to_owned()],
            ..ModelDetails::default()
        },
    );
    hf::write_config(&root, &config).unwrap();
}

#[test]
fn s9_18_s9_17_a_repo_not_on_the_computer_is_asked_of_hugging_face() {
    let setup = setup("s9_18_a_repo_is_asked", &HfConfig::default(), &[]);
    add_embedding_repo(&setup);
    let key = setup.found.bearer();
    let qwen = details(&setup, "Qwen%2FQwen3-4B-GGUF%3AQ4_K_M", &[&key]);
    assert_eq!(
        qwen,
        json!({
            "model": "Qwen/Qwen3-4B-GGUF:Q4_K_M",
            "name": null,
            "vision": true,
            "embedding": false,
            "gguf": true,
            "quant": "Q4_K_M",
            "native_context": null,
            "size_bytes": null,
            "downloaded": false,
            "loaded": false,
            "load_settings": null,
        })
    );
    assert_eq!(
        sent(&setup, "/api/models/Qwen/Qwen3-4B-GGUF/tree/main").len(),
        1
    );
    assert_eq!(sent(&setup, "/api/models/Qwen/Qwen3-4B-GGUF").len(), 2);
    assert!(sent(&setup, "/Qwen/").is_empty(), "nothing downloaded");

    let embed = details(&setup, "acme/Embed", &[&key]);
    assert_eq!(embed["quant"], json!(null));
    assert_eq!(embed["embedding"], json!(true));
    assert_eq!(embed["gguf"], json!(false));
    assert_eq!(embed["vision"], json!(false));

    // Not found reads as false.
    let nothing = details(&setup, "nobody/nothing:Q8_0", &[&key]);
    assert_eq!(
        (&nothing["gguf"], &nothing["vision"], &nothing["embedding"]),
        (&json!(false), &json!(false), &json!(false))
    );
    assert_eq!(nothing["quant"], json!("Q8_0"));

    // Not a repo's shape: 404, nothing asked.
    let before = sent(&setup, "/").len();
    for name in ["a%2Fb%2Fc", "acme%2F..", "nobody", "acme%2FX%3AQ%204"] {
        let path = format!("/admin/model-info?model={name}");
        let (status, code, _) = refusal(&get(&setup.found, &path, &[&key]));
        assert_eq!((status, code.as_str()), (404, "model_not_found"), "{name}");
    }
    assert_eq!(sent(&setup, "/").len(), before);
    finish(setup);
}

#[test]
fn s9_18_s17_5_s3_8_s3_15_whose_token_each_lookup_carries() {
    let setup = setup(
        "s9_18_s17_5_whose_token",
        &HfConfig::default(),
        &[("RUST_LOG", "trace")],
    );
    let key = setup.found.bearer();
    let cookie = cookie(&setup.found);
    let own = "X-Runvil-HF-Token:  caller-secret-for-repo  ";
    let tokens = |repo: &str| -> Vec<Option<String>> {
        sent(&setup, &format!("/api/models/{repo}"))
            .iter()
            .map(|request| request.header("authorization").map(str::to_owned))
            .collect()
    };
    // The key: no token, on both lookups.
    let answer = details(&setup, REPO, &[&key]);
    assert_eq!(answer["gguf"], json!(true));
    assert_eq!(tokens(REPO), [None, None]);
    // The page's cookie: the owner's token.
    details(&setup, REPO, &[&cookie, SITE]);
    let owner = Some(format!("Bearer {OWNER_TOKEN}"));
    assert_eq!(tokens(REPO)[2..], [owner.clone(), owner.clone()]);
    // A caller's own header, with the key or the cookie.
    details(&setup, REPO, &[&key, own]);
    details(&setup, REPO, &[&cookie, SITE, own]);
    let caller = Some("Bearer caller-secret-for-repo".to_owned());
    assert_eq!(
        tokens(REPO)[4..],
        [caller.clone(), caller.clone(), caller.clone(), caller]
    );

    // A gated repo: its files are refused with the key, read with the
    // owner's cookie.
    let locked = details(&setup, "acme/Locked-GGUF", &[&key]);
    assert_eq!(locked["gguf"], json!(false), "{locked}");
    let locked = details(&setup, "acme/Locked-GGUF", &[&cookie, SITE]);
    assert_eq!(locked["gguf"], json!(true), "{locked}");

    // A bad header: 400 before anything is sent.
    let before = sent(&setup, "/").len();
    let long = format!("X-Runvil-HF-Token: {}", "t".repeat(513));
    let path = format!("/admin/model-info?model={REPO}");
    assert_eq!(
        refusal(&get(&setup.found, &path, &[&key, &long])),
        (
            400,
            "malformed_request".to_owned(),
            "The X-Runvil-HF-Token header must be text of at most 512 characters.".to_owned()
        )
    );
    assert_eq!(sent(&setup, "/").len(), before);

    // No token in an answer or the log.
    let answer = get(&setup.found, &path, &[&key, own]);
    assert!(
        !answer.text().contains("caller-secret"),
        "{}",
        answer.text()
    );
    let written = fs::read_to_string(log_path(&setup.home)).unwrap();
    assert!(!written.contains("caller-secret-for-repo"));
    assert!(!written.contains(OWNER_TOKEN));
    finish(setup);
}

#[test]
fn s17_6_s9_18_a_refused_token_is_read_again_without_it() {
    let config = HfConfig {
        refused_tokens: vec!["stale-caller-token".to_owned()],
        ..HfConfig::default()
    };
    let setup = setup("s17_6_s9_18_refused_token", &config, &[]);
    let key = setup.found.bearer();
    let stale = "X-Runvil-HF-Token: stale-caller-token";
    let answer = details(&setup, REPO, &[&key, stale]);
    assert_eq!(
        (&answer["gguf"], &answer["vision"]),
        (&json!(true), &json!(true)),
        "{answer}"
    );
    let asked = sent(&setup, "/api/models/Qwen");
    assert!(
        asked
            .iter()
            .any(|request| request.header("authorization").is_none()),
        "read again without the token"
    );
    let log = fs::read_to_string(log_path(&setup.home)).unwrap();
    assert!(
        log.contains("Hugging Face refused the credential (401); read anonymously instead."),
        "{log}"
    );
    assert!(!log.contains("stale-caller-token"));
    finish(setup);
}

#[test]
fn s9_18_a_slow_model_page_reads_false_after_15_seconds_beside_the_file_list() {
    let config = HfConfig {
        page_wait_for: Some("open-page".to_owned()),
        ..HfConfig::default()
    };
    let setup = setup("s9_18_slow_model_page", &config, &[]);
    let key = setup.found.bearer();
    let port = setup.found.port;
    let path = format!("/admin/model-info?model={REPO}");
    let started = Instant::now();
    let asking = std::thread::spawn(move || {
        let mut connection = RawConnection::open(port).unwrap();
        connection
            .set_read_timeout(Duration::from_secs(60))
            .unwrap();
        connection
            .send(&format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{key}\r\n\r\n"
            ))
            .unwrap();
        connection.read_response().unwrap()
    });
    // Both lookups are under way while the model page is held.
    let tree = format!("/api/models/{REPO}/tree/main");
    let page = format!("/api/models/{REPO}");
    let both = || {
        let asked = sent(&setup, "/api/models/");
        asked.iter().any(|request| request.path() == tree)
            && asked.iter().any(|request| request.path() == page)
    };
    while !both() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "not both asked"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let answer = asking.join().unwrap();
    let took = started.elapsed();
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(
        (&body["gguf"], &body["vision"], &body["embedding"]),
        (&json!(true), &json!(true), &json!(false))
    );
    assert!(took >= Duration::from_millis(14_500), "{took:?}");
    assert!(took < Duration::from_secs(45), "{took:?}");
    fs::write(hf_root(&setup.home).join("open-page"), b"").unwrap();
    finish(setup);
}

/// Writes a download of `org/repo:quant` into the models folder of
/// `settings`, with its record (S-18.6).
fn download(settings: &Path, (org, repo, quant): (&str, &str, &str)) {
    let repo_dir = settings
        .parent()
        .unwrap()
        .join("models")
        .join(org)
        .join(repo);
    fs::create_dir_all(&repo_dir).unwrap();
    let file = format!("{repo}-{quant}.gguf");
    fs::write(repo_dir.join(&file), b"weights").unwrap();
    let record = json!({
        "model": [{"path": file, "size": 7, "sha256": null}],
        "mmproj": null,
        "helpers": []
    });
    fs::write(
        repo_dir.join(format!(".runvil-{quant}.json")),
        serde_json::to_vec_pretty(&record).unwrap(),
    )
    .unwrap();
}

#[test]
fn s9_18_s9_22_a_repo_with_a_quant_on_the_computer_is_answered_from_it() {
    let setup = setup("s9_18_s9_22_local_first", &HfConfig::default(), &[]);
    download(
        &settings_path(&setup.home),
        ("Qwen", "Qwen3-4B-GGUF", "Q8_0"),
    );
    let key = setup.found.bearer();
    // The plain repo name and the quant on the computer: local, nothing
    // asked of Hugging Face.
    for model in [REPO.to_owned(), format!("{REPO}:Q8_0")] {
        let answer = details(&setup, &model, &[&key]);
        assert_eq!(answer["name"], json!(format!("{REPO}:Q8_0")), "{answer}");
        assert_eq!(answer["downloaded"], json!(true), "{answer}");
        assert!(answer["load_settings"].is_object(), "{answer}");
    }
    assert!(sent(&setup, "/").is_empty(), "nothing asked");
    // Another quant, not on the computer: asked.
    let other = details(&setup, &format!("{REPO}:Q4_K_M"), &[&key]);
    assert_eq!(other["name"], json!(null));
    assert_eq!(other["downloaded"], json!(false));
    assert_eq!(sent(&setup, &format!("/api/models/{REPO}")).len(), 2);
    finish(setup);
}
