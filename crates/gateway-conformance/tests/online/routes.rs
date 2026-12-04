//! Old-style completions and Responses to online models, from outside
//! (milestone 19.12): an `openai` connection passes both on to
//! `<base_url>/completions` and `<base_url>/responses` with `model`
//! replaced and S-8.17's fields removed (S-16.4, S-16.6, S-16.8), its key
//! only (S-16.11); a keyless caller is refused first (S-3.7), then a
//! connection of another protocol (S-16.4) and a model of another kind
//! (S-16.5), before anything is sent. A Responses stream ends well at
//! `response.completed`, and an early stream's error is `response.failed`
//! (S-8.2).

use std::time::Duration;

use gateway_conformance::http::{RawResponse, send_post};
use gateway_fakes::provider::ProviderConfig;
use serde_json::{Value, json};

use crate::tests::{PROVIDER_KEY, Setup, key_line, refusal};

/// An Anthropic connection at the same fake, with one chat model.
const ANTHROPIC: &str = "[[endpoint]]\nid = \"anth\"\nprotocol = \"anthropic\"\n\
    base_url = \"https://api.anthropic.com/v1\"\napi_key = \"sk-anth-key\"\n\n\
    [[model]]\nname = \"anth/chat\"\nendpoints = [\"anth\"]\n";

/// A classifier on the fake provider's connection, for rerank.
const RERANKER: &str = "[[model]]
name = \"fake/rerank\"
upstream = \"real-rerank-1\"
\n    kind = \"classifier\"
context = 8192
endpoints = [\"fake\"]
";

/// `POST path` with `headers` and `body`, its body read whole whether
/// framed by `Content-Length` or chunked (a stream).
fn send(setup: &Setup, path: &str, headers: &[&str], body: &Value) -> RawResponse {
    let mut connection = send_post(setup.found.port, path, headers, &body.to_string()).unwrap();
    connection
        .set_read_timeout(Duration::from_secs(30))
        .unwrap();
    let mut answer = connection.read_head().unwrap();
    let chunked = answer
        .header("transfer-encoding")
        .is_some_and(|value| value.eq_ignore_ascii_case("chunked"));
    if chunked {
        while let Some(chunk) = connection.read_chunk().unwrap() {
            answer.body.extend(chunk);
        }
    } else {
        let length = answer
            .header("content-length")
            .map_or(0, |length| length.parse().unwrap());
        answer.body = connection.take(length).unwrap();
    }
    answer
}

#[test]
fn s16_6_s16_4_s16_8_s16_11_completions_and_responses_are_passed_on() {
    let setup = Setup::new(
        "s16_6_completions_and_responses_passed_on",
        &ProviderConfig::default(),
        &key_line(),
        "",
    );
    let bearer = setup.found.bearer();
    // An old-style completion, its fields as sent (no S-4.4 checks online).
    let body = json!({"model": "fake/chat", "prompt": "", "echo": true, "client_thread_id": "t"});
    let answer = send(
        &setup,
        "/v1/completions",
        &[&bearer, "X-Caller: mine"],
        &body,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["object"], "text_completion");
    let body = json!({"model": "fake/chat", "input": "Hi", "previous_response_id": "resp_0", "cancel_token": "c"});
    let answer = send(&setup, "/v1/responses", &[&bearer], &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["object"], "response");
    let sent = setup.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].path(), "/v1/completions");
    assert_eq!(
        sent[0].body,
        json!({"model": "real-model-1", "prompt": "", "echo": true}).to_string()
    );
    assert_eq!(sent[1].path(), "/v1/responses");
    assert_eq!(
        sent[1].body,
        json!({"model": "real-model-1", "input": "Hi", "previous_response_id": "resp_0"})
            .to_string()
    );
    for request in &sent {
        assert_eq!(
            request.header("authorization"),
            Some(format!("Bearer {PROVIDER_KEY}").as_str())
        );
        assert!(request.header("x-caller").is_none());
        assert!(!request.body.contains("gateway-key"));
    }
    // A Responses stream ends at `response.completed`, with nothing added.
    let streamed = json!({"model": "fake/chat", "input": "Hi", "stream": true});
    let answer = send(&setup, "/v1/responses", &[&bearer], &streamed);
    assert_eq!(answer.status, 200);
    let text = answer.text();
    assert!(text.ends_with("\n\n"), "{text}");
    assert!(
        text.trim_end()
            .lines()
            .any(|line| line == "event: response.completed"),
        "{text}"
    );
    assert!(!text.contains("\"error\""), "{text}");
    setup.finish();
}

#[test]
#[rustfmt::skip]
fn s3_7_s16_4_s16_5_refusals_come_before_anything_is_sent() {
    let setup = Setup::new(
        "s3_7_s16_4_s16_5_online_route_refusals",
        &ProviderConfig::default(),
        &key_line(),
        ANTHROPIC,
    );
    let bearer = setup.found.bearer();
    let key = [bearer.as_str()];
    let cases: [(&str, bool, &str, u16, &str, &str); 12] = [
        ("/v1/completions", false, "fake/chat", 401, "unauthorized", "Online models need the Gateway's API key: send Authorization: Bearer <key>."),
        ("/v1/responses", false, "fake/chat", 401, "unauthorized", "Online models need the Gateway's API key: send Authorization: Bearer <key>."),
        ("/v1/completions", false, "nope", 404, "model_not_found", "The model `nope` does not exist."),
        ("/v1/completions", true, "anth/chat", 400, "route_unsupported", "`/v1/completions` is not available for the online model `anth/chat`"),
        ("/v1/responses", true, "anth/chat", 400, "route_unsupported", "`/v1/responses` is not available for the online model `anth/chat`"),
        ("/v1/completions", true, "fake/embed", 400, "kind_mismatch", "The model `fake/embed` is a embedding model; this route needs a chat model."),
        ("/v1/responses", true, "fake/embed", 400, "kind_mismatch", "The model `fake/embed` is a embedding model; this route needs a chat model."),
        ("/v1/embeddings", true, "fake/chat", 400, "kind_mismatch", "The model `fake/chat` is a chat model; this route needs a embedding model."),
        ("/v1/embeddings", true, "anth/chat", 400, "route_unsupported", "`/v1/embeddings` is not available for the online model `anth/chat`"),
        ("/v1/rerank", true, "fake/chat", 400, "kind_mismatch", "The model `fake/chat` is a chat model; this route needs a classifier model."),
        ("/v1/rerank", true, "anth/chat", 400, "route_unsupported", "`/v1/rerank` is not available for the online model `anth/chat`"),
        // The key comes first: a keyless caller learns nothing more.
        ("/v1/responses", false, "anth/chat", 401, "unauthorized", "Online models need the Gateway's API key: send Authorization: Bearer <key>."),
    ];
    for (path, keyed, model, status, code, message) in cases {
        let body = json!({"model": model, "prompt": "a", "input": "a", "query": "a", "documents": ["a"]});
        let answer = send(&setup, path, if keyed { &key } else { &[] }, &body);
        let (got, _, got_code, got_message) = refusal(&answer);
        assert_eq!((got, got_code.as_str(), got_message.as_str()), (status, code, message), "{path} {model}");
    }
    assert!(setup.sent().is_empty(), "nothing is sent before the checks pass");
    setup.finish();
}

#[test]
fn s15_31_s16_4_s16_5_embeddings_are_passed_on_to_an_embedding_model() {
    let setup = Setup::new(
        "s15_31_online_embeddings_passed_on",
        &ProviderConfig::default(),
        &key_line(),
        "",
    );
    let bearer = setup.found.bearer();
    // `truncate` and `dimensions` go on unchanged online (S-16.5).
    let body = json!({"model": "fake/embed", "input": ["a", "b"], "truncate": false,
        "dimensions": 3, "client_run_id": "r"});
    let answer = send(&setup, "/v1/embeddings", &[&bearer], &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["data"].as_array().unwrap().len(), 2);
    let sent = setup.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path(), "/v1/embeddings");
    // The upstream model name, and only the provider's own key (S-16.11).
    assert_eq!(
        sent[0].body,
        json!({"model": "fake/embed", "input": ["a", "b"], "truncate": false, "dimensions": 3})
            .to_string()
    );
    assert_eq!(
        sent[0].header("authorization"),
        Some(format!("Bearer {PROVIDER_KEY}").as_str())
    );
    assert!(!sent[0].body.contains("gateway-key"));
    for (name, value) in &sent[0].headers {
        assert!(!value.contains("gateway-key"), "{name}: {value}");
    }
    setup.finish();
}

#[test]
fn s8_2_s8_5_an_online_response_s_early_stream_fails_as_response_failed() {
    let config = ProviderConfig {
        delay_ms: 4000,
        ..ProviderConfig::default()
    };
    let setup = Setup::new(
        "s8_2_online_response_early_stream",
        &config,
        &key_line(),
        "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 2\n",
    );
    let bearer = setup.found.bearer();
    let streamed = json!({"model": "fake/chat", "input": "Hi", "stream": true});
    let started = std::time::Instant::now();
    let answer = send(&setup, "/v1/responses", &[&bearer], &streamed);
    assert!(started.elapsed() < Duration::from_secs(4));
    assert_eq!(answer.status, 200);
    let text = answer.text();
    assert!(text.starts_with(": keep-alive\n\n"), "{text}");
    let failed = json!({"type": "response.failed", "response": {"status": "failed",
        "error": {"code": "first_token_timeout", "message": "no reply within 2 s"}}});
    let last = text.trim_end().rsplit("\n\n").next().unwrap();
    let data = last.strip_prefix("event: response.failed\ndata: ").unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(data).unwrap(),
        failed,
        "{text}"
    );
    assert!(text.ends_with("\n\n"), "{text}");
    assert!(!text.contains("[DONE]"));
    // Old-style completions keep the chat route's event and `data: [DONE]`.
    let streamed = json!({"model": "fake/chat", "prompt": "Hi", "stream": true});
    let text = send(&setup, "/v1/completions", &[&bearer], &streamed).text();
    assert!(text.contains("\"code\":\"first_token_timeout\""), "{text}");
    assert!(text.ends_with("data: [DONE]\n\n"), "{text}");
    setup.finish();
}

#[test]
fn s16_4_s4_8_anthropic_messages_are_refused_on_an_openai_connection() {
    let setup = Setup::new(
        "s16_4_messages_on_an_openai_connection",
        &ProviderConfig::default(),
        &key_line(),
        "",
    );
    let bearer = setup.found.bearer();
    for path in ["/v1/messages", "/v1/messages/count_tokens"] {
        let body = json!({"model": "fake/chat", "max_tokens": 5, "messages": []});
        let answer = send(&setup, path, &[&bearer], &body);
        assert_eq!(answer.status, 400, "{path}");
        assert_eq!(
            answer.json().unwrap(),
            json!({"type": "error", "request_id": null, "error": {"type": "invalid_request_error",
                "message": format!("`{path}` is not available for the online model `fake/chat`")}}),
            "{path}"
        );
    }
    assert!(setup.sent().is_empty(), "nothing is sent");
    setup.finish();
}

#[test]
fn s15_43_s16_5_rerank_is_passed_on_to_a_classifier_and_its_answer_names_the_model_asked() {
    let setup = Setup::new(
        "s15_43_online_rerank_passed_on",
        &ProviderConfig::default(),
        &key_line(),
        RERANKER,
    );
    let bearer = setup.found.bearer();
    let body = json!({"model": "fake/rerank", "query": "red fruit",
        "documents": ["a car", "a red apple", "a road"], "top_n": 2, "client_run_id": "r"});
    let answer = send(&setup, "/v1/rerank", &[&bearer], &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let reply = answer.json().unwrap();
    // The provider named its own model; the answer names the one asked.
    assert_eq!(reply["model"], "fake/rerank");
    let results = reply["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["index"], 1);
    let sent = setup.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path(), "/v1/rerank");
    // The upstream model name, S-8.17's fields removed, the rest as sent.
    assert_eq!(
        sent[0].body,
        json!({"model": "real-rerank-1", "query": "red fruit",
            "documents": ["a car", "a red apple", "a road"], "top_n": 2})
        .to_string()
    );
    assert_eq!(
        sent[0].header("authorization"),
        Some(format!("Bearer {PROVIDER_KEY}").as_str())
    );
    setup.finish();
}
