//! Rerank from outside (C-15.2, S-15.43, S-15.44, C-11.3): the model
//! server of a classifier is started with `--reranking` after the
//! Gateway's options, documents are ranked and `top_n` cuts the list, and
//! refusals come before anything is sent.

use gateway_fakes::llama::{self, Control};
use serde_json::{Value, json};

use super::setup::{Setup, error};

/// A model whose entry says `kind = "classifier"` (`setup.rs`).
const RERANKER: &str = "tiny-rerank";
const ROUTE: &str = "/v1/rerank";

#[test]
fn c15_2_s15_43_s15_44_three_documents_are_ranked_and_top_n_cuts_the_list() {
    let setup = Setup::new(
        "c15_2_three_documents_are_ranked",
        &Control::default(),
        &[RERANKER, "tiny"],
        "",
    );
    let documents = ["a car", "a red apple", "red"];
    let body = json!({"model": RERANKER, "query": "red apple", "documents": documents});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let reply: Value = answer.json().unwrap();
    assert_eq!(reply["model"], RERANKER);
    let results = reply["results"].as_array().unwrap();
    let order: Vec<u64> = results
        .iter()
        .map(|result| result["index"].as_u64().unwrap())
        .collect();
    assert_eq!(order, [1, 2, 0]);
    let scores: Vec<f64> = results
        .iter()
        .map(|result| result["relevance_score"].as_f64().unwrap())
        .collect();
    assert!(
        scores.windows(2).all(|pair| pair[0] >= pair[1]),
        "{scores:?}"
    );
    // `top_n` cuts the list, and goes to the model server as it came.
    let body = json!({"model": RERANKER, "query": "red apple", "documents": documents, "top_n": 1});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["results"].as_array().unwrap().len(),
        1
    );
    let sent = setup.received(ROUTE);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].json().unwrap(), body);
    // It lists as a classifier while ready (S-15.44).
    let listed: Value = setup.get("/v1/models", true).json().unwrap();
    let kind = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == RERANKER)
        .map(|entry| entry["kind"].clone());
    assert_eq!(kind, Some(json!("classifier")));
    // Only the classifier was started with `--reranking`, never in embedding mode.
    let runs = llama::runs(&setup.state_dir()).unwrap();
    let flags = |name: &str| {
        runs.iter()
            .filter(|run| run.start.is_some())
            .filter(|run| run.args.argv.iter().any(|arg| arg.contains(name)))
            .map(|run| {
                (
                    run.args.argv.iter().any(|arg| arg == "--reranking"),
                    run.args.argv.iter().any(|arg| arg == "--embeddings"),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(flags(RERANKER), [(true, false)]);
    assert_eq!(flags("tiny.gguf"), [(false, false)]);
    setup.finish();
}

#[test]
fn c11_3_s15_43_refusals_come_before_anything_is_sent() {
    let setup = Setup::new(
        "c11_3_rerank_refusals",
        &Control::default(),
        &[RERANKER, "tiny"],
        "",
    );
    let cases = [
        (
            json!({"model": "nope", "query": "q", "documents": ["a"]}),
            true,
            404,
            "model_not_found",
        ),
        (
            json!({"model": "tiny", "query": "q", "documents": ["a"]}),
            true,
            400,
            "kind_mismatch",
        ),
        (
            json!({"model": RERANKER, "query": " ", "documents": ["a"]}),
            true,
            400,
            "malformed_request",
        ),
        (
            json!({"model": RERANKER, "query": "q", "documents": []}),
            true,
            400,
            "malformed_request",
        ),
        (
            json!({"model": RERANKER, "query": "q", "documents": ["a"]}),
            false,
            401,
            "unauthorized",
        ),
    ];
    for (body, keyed, status, code) in cases {
        let answer = setup.post_whole(ROUTE, &body.to_string(), keyed);
        let (got, got_code, _) = error(&answer);
        assert_eq!((got, got_code.as_str()), (status, code), "{body}");
    }
    assert!(setup.received(ROUTE).is_empty());
    setup.finish();
}
