//! Embeddings from outside (C-15.1, S-15.31, S-15.32, S-15.33, S-15.35,
//! C-11.3): the model server of an embedding model is started with
//! `--embeddings` after the Gateway's options, two strings give two
//! vectors, `truncate` and `dimensions` never reach the model server, a
//! chat model is a `kind_mismatch` and a keyless request is refused.

use gateway_fakes::llama::{self, Control};
use serde_json::{Value, json};

use super::setup::{Setup, error};

/// A model whose name makes it an embedding model (S-9.16).
const EMBEDDER: &str = "tiny-embedding";
const ROUTE: &str = "/v1/embeddings";

#[test]
fn c15_1_s15_31_two_strings_give_two_vectors_and_the_model_runs_in_embedding_mode() {
    let setup = Setup::new(
        "c15_1_two_strings_give_two_vectors",
        &Control::default(),
        &[EMBEDDER, "tiny"],
        "",
    );
    let body = json!({"model": EMBEDDER, "input": ["first", "second"], "truncate": true,
        "dimensions": 3});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let reply: Value = answer.json().unwrap();
    assert_eq!(reply["object"], "list");
    assert_eq!(reply["data"].as_array().unwrap().len(), 2);
    assert_eq!(reply["data"][1]["index"], 1);
    // `truncate` and `dimensions` stay with the Gateway (S-15.34, S-15.35).
    let sent = setup.received(ROUTE);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].json().unwrap(),
        json!({"model": EMBEDDER, "input": ["first", "second"]})
    );
    // Only the embedding model was started with `--embeddings` (S-15.33).
    let runs = llama::runs(&setup.state_dir()).unwrap();
    let embedding = |name: &str| {
        runs.iter()
            .filter(|run| run.start.is_some())
            .filter(|run| run.args.argv.iter().any(|arg| arg.contains(name)))
            .map(|run| run.args.argv.iter().any(|arg| arg == "--embeddings"))
            .collect::<Vec<_>>()
    };
    assert_eq!(embedding(EMBEDDER), [true]);
    assert_eq!(embedding("tiny.gguf"), [false]);
    // Without a model, the loaded embedding model answers (S-15.32).
    let answer = setup.post_whole(ROUTE, r#"{"input": "one"}"#, true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    setup.finish();
}

#[test]
fn c11_3_s15_31_s15_35_refusals_come_before_anything_is_sent() {
    let setup = Setup::new(
        "c11_3_embeddings_refusals",
        &Control::default(),
        &[EMBEDDER, "tiny"],
        // A model with a `kind` in its entry that is not loaded.
        "[[local_model]]
name = \"ranker\"
source = \"org/ranker-GGUF:Q4_K_M\"
kind = \"classifier\"
",
    );
    let cases = [
        (
            json!({"model": "ranker", "input": "a"}),
            true,
            400,
            "kind_mismatch",
        ),
        (
            json!({"model": "tiny", "input": "a"}),
            true,
            400,
            "kind_mismatch",
        ),
        (
            json!({"model": "nope", "input": "a"}),
            true,
            404,
            "model_not_found",
        ),
        (
            json!({"model": EMBEDDER, "input": []}),
            true,
            400,
            "malformed_request",
        ),
        (
            json!({"model": EMBEDDER, "input": "a", "dimensions": 4}),
            true,
            400,
            "unsupported_parameter",
        ),
        (
            json!({"model": EMBEDDER, "input": "a"}),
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
    // Only the width check reached the model server.
    assert_eq!(setup.received(ROUTE).len(), 1);
    setup.finish();
}
