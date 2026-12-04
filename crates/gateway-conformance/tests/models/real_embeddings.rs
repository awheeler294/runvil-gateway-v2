//! Feature 21's real-model check (milestone 24.13): `/v1/embeddings` and
//! `/v1/rerank` with a real embedding model, a real reranker and the
//! default embedding helper, behind the real llama-server (S-15.31 to
//! S-15.35, S-15.43, S-15.44, S-16.5, C-11.3).
//!
//! Needs `RUNVIL_GATEWAY_TEST_LLAMA_SERVER` (the program),
//! `RUNVIL_GATEWAY_TEST_EMBED_GGUF` (bge-small-en-v1.5 F16) and
//! `RUNVIL_GATEWAY_TEST_RERANK_GGUF` (a bge reranker); without them it
//! passes quietly. The helper's copy of the embedding file is put in the
//! test home's models folder, where it is found with Hugging Face off.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
use gateway_conformance::http::{post, request};
use gateway_conformance::{GatewayCommand, NO_HF, TestHome};
use serde_json::{Value, json};

use super::super::tests::{toml_path, wait_until_closed};
use super::server_logs;

const HELPER: &str = "unsloth/bge-small-en-v1.5";
const HELPER_FILE: &str = "bge-small-en-v1.5-F16.gguf";
const HELPER_REPO: [&str; 2] = ["unsloth", "bge-small-en-v1.5-GGUF"];
const WIDTH: usize = 384;

fn call(found: &Discovery, path: &str, body: &Value) -> (u16, Value) {
    let answer = post(found.port, path, &[&found.bearer()], &body.to_string()).unwrap();
    let status = answer.status;
    (status, answer.json().unwrap_or(Value::Null))
}

fn vector(item: &Value) -> Vec<f64> {
    item["embedding"]
        .as_array()
        .unwrap()
        .iter()
        .map(|number| number.as_f64().unwrap())
        .collect()
}

fn cosine(a: &[f64], b: &[f64]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    dot / (norm(a) * norm(b))
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one real run in order: each step needs the one before"
)]
fn s15_31_s15_32_s15_35_s15_43_s16_5_c11_3_real_embeddings_helper_and_rerank() {
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let (Some(program), Some(embed), Some(rerank)) = (
        env("RUNVIL_GATEWAY_TEST_LLAMA_SERVER"),
        env("RUNVIL_GATEWAY_TEST_EMBED_GGUF"),
        env("RUNVIL_GATEWAY_TEST_RERANK_GGUF"),
    ) else {
        eprintln!("skipped: set RUNVIL_GATEWAY_TEST_LLAMA_SERVER, _EMBED_GGUF and _RERANK_GGUF");
        return;
    };
    assert!(embed.is_file() && rerank.is_file());
    let home = TestHome::new("real_embeddings").unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"real-test-key\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n\n\
             [[local_model]]\nname = \"embed-real\"\nsource = \"{}\"\nkind = \"embedding\"\ncontext = 2048\n\n\
             [[local_model]]\nname = \"rerank-real\"\nsource = \"{}\"\nkind = \"classifier\"\ncontext = 2048\n\n\
             [[profile]]\nname = \"default\"\nmodels = [\"embed-real\", \"rerank-real\"]\n",
            toml_path(&embed),
            toml_path(&rerank)
        ),
    )
    .unwrap();
    gateway_conformance::select_profile(&settings, "default").unwrap();
    // The helper's file, where the models folder keeps a repo's files.
    let folder = HELPER_REPO
        .iter()
        .fold(home.home().join(".runvil").join("models"), |p, s| p.join(s));
    fs::create_dir_all(&folder).unwrap();
    fs::copy(&embed, folder.join(HELPER_FILE)).unwrap();
    let command = GatewayCommand::new(&home).env("RUNVIL_LLAMA_SERVER", &program);
    let (gateway, found) = start_live(&home, command).unwrap();
    let begun = Instant::now();
    loop {
        let list: Value = request(found.port, "GET", "/v1/models", &[&found.bearer()])
            .unwrap()
            .json()
            .unwrap();
        if list["data"].as_array().is_some_and(|d| d.len() == 2) {
            break;
        }
        let log = fs::read_to_string(log_path(&home)).unwrap_or_default();
        assert!(
            begun.elapsed() < Duration::from_secs(600),
            "{log}\n{}",
            server_logs(&home)
        );
        std::thread::sleep(Duration::from_millis(500));
    }
    eprintln!("both models listed after {:?}", begun.elapsed());

    // Embeddings from the configured model: width, order, meaning.
    let texts = [
        "A cat sat on the mat.",
        "A kitten rests on the rug.",
        "Quarterly tax filing deadlines.",
    ];
    let (code, answer) = call(
        &found,
        "/v1/embeddings",
        &json!({"model": "embed-real", "input": texts}),
    );
    assert_eq!(code, 200, "{answer}\n{}", server_logs(&home));
    let data = answer["data"].as_array().unwrap();
    assert_eq!(data.len(), 3, "{answer}");
    let vectors: Vec<Vec<f64>> = data.iter().map(vector).collect();
    for (at, (item, v)) in data.iter().zip(&vectors).enumerate() {
        assert_eq!((item["index"].as_u64(), v.len()), (Some(at as u64), WIDTH));
    }
    let (near, far) = (
        cosine(&vectors[0], &vectors[1]),
        cosine(&vectors[0], &vectors[2]),
    );
    eprintln!("cosine near {near:.3}, far {far:.3}");
    assert!(near > far, "{near} {far}");
    assert_eq!(answer["model"], "embed-real", "{answer}");

    // `dimensions`: the real width passes, another is refused.
    let (code, answer) = call(
        &found,
        "/v1/embeddings",
        &json!({"model": "embed-real", "input": "hi", "dimensions": WIDTH}),
    );
    assert_eq!(code, 200, "{answer}");
    let (code, answer) = call(
        &found,
        "/v1/embeddings",
        &json!({"model": "embed-real", "input": "hi", "dimensions": 100}),
    );
    eprintln!("wrong dimensions: {code} {answer}");
    assert!(code >= 400, "{answer}");

    // base64: a string of 4 * WIDTH bytes.
    let (code, answer) = call(
        &found,
        "/v1/embeddings",
        &json!({"model": "embed-real", "input": "hi", "encoding_format": "base64"}),
    );
    assert_eq!(code, 200, "{answer}");
    let text = answer["data"][0]["embedding"].as_str().unwrap();
    assert_eq!(text.len(), (WIDTH * 4).div_ceil(3) * 4, "{text}");

    // The default helper, named by the setting: same weights, same meaning.
    let t = Instant::now();
    let (code, answer) = call(
        &found,
        "/v1/embeddings",
        &json!({"model": HELPER, "input": texts}),
    );
    eprintln!("helper first request {:?}: {code}", t.elapsed());
    assert_eq!(code, 200, "{answer}\n{}", server_logs(&home));
    let helped: Vec<Vec<f64>> = answer["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(vector)
        .collect();
    assert_eq!(helped.len(), 3);
    assert_eq!(helped[0].len(), WIDTH);
    let same = cosine(&helped[0], &vectors[0]);
    eprintln!("helper against configured: {same:.4}");
    assert!(same > 0.99, "{same}");
    let state: Value = request(
        found.port,
        "GET",
        "/admin/embedding-model",
        &[&found.bearer()],
    )
    .unwrap()
    .json()
    .unwrap();
    eprintln!("embedding-model state: {state}");

    // Rerank: the relevant document first, top_n respected.
    let (code, answer) = call(
        &found,
        "/v1/rerank",
        &json!({"model": "rerank-real", "query": "What is the capital of France?",
            "documents": ["Berlin is the capital of Germany.", "Paris is the capital of France.",
                "Bananas are yellow and sweet."]}),
    );
    assert_eq!(code, 200, "{answer}\n{}", server_logs(&home));
    let results = answer["results"].as_array().unwrap();
    assert_eq!(results.len(), 3, "{answer}");
    assert_eq!(results[0]["index"], 1, "{answer}");
    let scores: Vec<f64> = results
        .iter()
        .map(|r| r["relevance_score"].as_f64().unwrap())
        .collect();
    assert!(scores.windows(2).all(|w| w[0] >= w[1]), "{scores:?}");
    eprintln!("rerank scores {scores:?}");
    let (code, answer) = call(
        &found,
        "/v1/rerank",
        &json!({"model": "rerank-real", "query": "What is the capital of France?", "top_n": 1,
            "documents": ["Berlin is the capital of Germany.", "Paris is the capital of France."]}),
    );
    assert_eq!(code, 200, "{answer}");
    assert_eq!(answer["results"].as_array().unwrap().len(), 1, "{answer}");
    assert_eq!(answer["results"][0]["index"], 1, "{answer}");

    // kind_mismatch both ways (C-11.3).
    let (code, answer) = call(
        &found,
        "/v1/embeddings",
        &json!({"model": "rerank-real", "input": "hi"}),
    );
    // A local model known not to make embeddings is answered by the
    // default helper (S-15.32), not refused.
    assert_eq!(code, 200, "{}", answer["error"]);
    assert_eq!(answer["model"], HELPER);
    let (code, answer) = call(
        &found,
        "/v1/rerank",
        &json!({"model": "embed-real", "query": "q", "documents": ["d"]}),
    );
    assert_eq!(code, 400, "{answer}");
    assert!(answer.to_string().contains("kind_mismatch"), "{answer}");
    eprintln!("whole check {:?}", begun.elapsed());

    let ports: Vec<u16> = server_logs(&home)
        .lines()
        .filter_map(|line| line.strip_prefix("--- llama-"))
        .filter_map(|name| name.strip_suffix(".log")?.rsplit('-').next()?.parse().ok())
        .collect();
    gateway.kill().unwrap();
    for port in ports {
        wait_until_closed(port, Duration::from_secs(30));
    }
    home.remove().unwrap();
}
