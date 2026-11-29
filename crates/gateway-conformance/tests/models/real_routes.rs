//! Feature 14's serving routes with the real model behind the built
//! Gateway (milestone 19.14): old-style completions, Responses and
//! Anthropic Messages, plain and streamed (S-4.4, S-4.6, S-4.9); the
//! counts (S-4.5, S-4.7); `/tokenize` and `/detokenize` (S-4.10); `/props`,
//! `/metrics` and `/slots` (S-4.11, S-4.12); llama-server's router routes
//! and `/health` (S-4.13, S-4.15); and an error from the model server on
//! `/v1/messages` in Anthropic's shape (S-4.8, S-4.18). Only the shape of
//! the answers is checked, never the model's wording.

use std::fmt::Write as _;
use std::time::Duration;

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{RawResponse, request, send_post};
use serde_json::{Value, json};

use super::super::tests::{listening, wait_until_closed};
use super::{CONTEXT, NAME, finish, server_logs, start};

/// How long one read of a reply may wait.
const READ: Duration = Duration::from_secs(180);

/// `POST path` with `body` and the key, its body read whole whether framed
/// by `Content-Length` or chunked (a stream, or a reply the Gateway changed
/// as it passed).
fn post_whole(found: &Discovery, path: &str, body: &Value) -> RawResponse {
    let bearer = found.bearer();
    let body = body.to_string();
    let mut connection = send_post(found.port, path, &[&bearer], &body).unwrap();
    connection.set_read_timeout(READ).unwrap();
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

/// A 200 answer's JSON body, or a failure naming what came instead.
fn ok_json(answer: &RawResponse, what: &str) -> Value {
    assert_eq!(answer.status, 200, "{what}: {}", answer.text());
    answer.json().unwrap()
}

/// `GET path`, with the key when `key`.
fn get(found: &Discovery, path: &str, key: bool) -> RawResponse {
    let bearer = found.bearer();
    let headers: &[&str] = if key { &[&bearer] } else { &[] };
    request(found.port, "GET", path, headers).unwrap()
}

/// Each event of a stream's `text` without its keep-alives: its name
/// (empty when none) and its data (`[DONE]` as a string).
fn events(text: &str) -> Vec<(String, Value)> {
    text.split("\n\n")
        .filter_map(|event| {
            let name = event
                .lines()
                .find_map(|line| line.strip_prefix("event: "))
                .unwrap_or_default();
            let data = event.lines().find_map(|line| line.strip_prefix("data: "))?;
            let data = serde_json::from_str(data).unwrap_or_else(|_| json!(data));
            Some((name.to_owned(), data))
        })
        .collect()
}

/// Checks a streamed answer's head; its events.
fn stream_events(answer: &RawResponse, what: &str) -> Vec<(String, Value)> {
    assert_eq!(answer.status, 200, "{what}: {}", answer.text());
    assert_eq!(
        answer.header("content-type"),
        Some("text/event-stream"),
        "{what}"
    );
    let got = events(&answer.text());
    assert!(!got.is_empty(), "{what}: {}", answer.text());
    got
}

#[test]
fn s4_4_real_old_style_completions_plain_and_streamed() {
    let Some(model) = start("real_routes_completions", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    let route = "/v1/completions";
    let body = json!({"model": NAME, "prompt": "Once upon a time", "max_tokens": 16});
    let answer = post_whole(found, route, &body);
    let reply = ok_json(&answer, "plain");
    assert!(
        reply["id"]
            .as_str()
            .unwrap_or_default()
            .starts_with("cmpl-"),
        "{reply}"
    );
    assert!(!answer.text().contains("chatcmpl-"), "{reply}");
    assert_eq!(reply["object"], "text_completion", "{reply}");
    assert!(reply["choices"][0]["text"].is_string(), "{reply}");
    assert!(reply["choices"][0]["finish_reason"].is_string(), "{reply}");
    eprintln!("plain: {reply}");
    // Streamed, the usage not asked for: `cmpl-` chunks, no usage, `[DONE]`.
    let mut body = body;
    body["stream"] = json!(true);
    let answer = post_whole(found, route, &body);
    let got = stream_events(&answer, "streamed");
    assert!(!answer.text().contains("chatcmpl-"), "{}", answer.text());
    assert_eq!(got.last().unwrap().1, json!("[DONE]"), "{}", answer.text());
    let chunks = &got[..got.len() - 1];
    assert!(!chunks.is_empty(), "{}", answer.text());
    for (name, chunk) in chunks {
        assert_eq!(name, "", "{chunk}");
        assert!(chunk.get("error").is_none(), "{chunk}");
        assert!(chunk.get("usage").is_none(), "{chunk}");
        assert!(
            chunk["id"]
                .as_str()
                .unwrap_or_default()
                .starts_with("cmpl-"),
            "{chunk}"
        );
        assert_eq!(chunk["object"], "text_completion", "{chunk}");
    }
    // Asked for, the usage comes.
    body["stream_options"] = json!({"include_usage": true});
    let answer = post_whole(found, route, &body);
    let got = stream_events(&answer, "streamed with usage");
    assert_eq!(got.last().unwrap().1, json!("[DONE]"), "{}", answer.text());
    assert!(
        got.iter().any(|(_, chunk)| chunk["usage"].is_object()),
        "{}",
        answer.text()
    );
    eprintln!("streamed: {} events", got.len());
    finish(model);
}

#[test]
fn s4_9_real_responses_plain_and_streamed() {
    let Some(model) = start("real_routes_responses", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    let route = "/v1/responses";
    let body = json!({"model": NAME, "input": "Say hello.", "max_output_tokens": 32});
    let reply = ok_json(&post_whole(found, route, &body), "plain");
    assert_eq!(reply["object"], "response", "{reply}");
    assert!(
        reply["id"].as_str().is_some_and(|id| !id.is_empty()),
        "{reply}"
    );
    assert!(reply["output"].is_array(), "{reply}");
    assert!(reply["status"].is_string(), "{reply}");
    eprintln!("plain: {reply}");
    let mut body = body;
    body["stream"] = json!(true);
    let answer = post_whole(found, route, &body);
    let got = stream_events(&answer, "streamed");
    assert_eq!(got[0].0, "response.created", "{}", answer.text());
    assert!(
        got.iter().all(|(name, data)| name != "error"
            && name != "response.failed"
            && data.get("error").is_none_or(Value::is_null)),
        "{}",
        answer.text()
    );
    // It ends at its own last event; a `[DONE]` may follow only that.
    let named: Vec<&str> = got
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| !name.is_empty())
        .collect();
    let last = named.last().copied().unwrap_or_default();
    assert!(
        matches!(last, "response.completed" | "response.incomplete"),
        "{}",
        answer.text()
    );
    let after_last = got.iter().rposition(|(name, _)| name == last).unwrap();
    assert!(
        got[after_last + 1..]
            .iter()
            .all(|(_, data)| data == &json!("[DONE]")),
        "{}",
        answer.text()
    );
    eprintln!(
        "streamed: {} events, ending {last}, [DONE] {}",
        got.len(),
        got.len() > after_last + 1
    );
    finish(model);
}

#[test]
fn s4_6_real_messages_plain_and_streamed() {
    let Some(model) = start("real_routes_messages", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    let route = "/v1/messages";
    let body = json!({"model": NAME, "max_tokens": 32, "system": "Be brief.",
        "messages": [{"role": "user", "content": "Say hello."}]});
    let reply = ok_json(&post_whole(found, route, &body), "plain");
    assert_eq!(reply["type"], "message", "{reply}");
    assert_eq!(reply["role"], "assistant", "{reply}");
    assert!(
        reply["id"].as_str().is_some_and(|id| !id.is_empty()),
        "{reply}"
    );
    assert!(reply["content"].is_array(), "{reply}");
    assert!(reply["stop_reason"].is_string(), "{reply}");
    assert!(reply["usage"]["input_tokens"].is_u64(), "{reply}");
    eprintln!("plain: {reply}");
    let mut body = body;
    body["stream"] = json!(true);
    let answer = post_whole(found, route, &body);
    let got = stream_events(&answer, "streamed");
    assert!(!answer.text().contains("[DONE]"), "{}", answer.text());
    assert_eq!(got[0].0, "message_start", "{}", answer.text());
    assert_eq!(got.last().unwrap().0, "message_stop", "{}", answer.text());
    assert!(
        got.iter()
            .all(|(name, data)| name != "error" && !name.is_empty() && data["type"] == json!(name)),
        "{}",
        answer.text()
    );
    assert!(
        got.iter().any(|(name, _)| name == "message_delta"),
        "{}",
        answer.text()
    );
    eprintln!(
        "streamed: {:?}",
        got.iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
    );
    finish(model);
}

#[test]
fn s4_5_s4_7_s4_10_real_counts_and_a_tokenize_round_trip() {
    let Some(model) = start("real_routes_counts", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    let messages = json!([{"role": "user", "content": "Hello there, how are you?"}]);
    let chat = json!({"model": NAME, "messages": messages});
    let count = ok_json(
        &post_whole(found, "/v1/chat/completions/count_tokens", &chat),
        "chat count",
    );
    assert!(
        count["input_tokens"].as_u64().unwrap_or_default() > 0,
        "{count}"
    );
    assert_eq!(count["model"], NAME, "{count}");
    let count = ok_json(
        &post_whole(found, "/v1/messages/count_tokens", &chat),
        "messages count",
    );
    assert!(
        count["input_tokens"].as_u64().unwrap_or_default() > 0,
        "{count}"
    );
    eprintln!("counts: {count}");
    let text = "Hello world, the river flows past the old mill.";
    let tokens = ok_json(
        &post_whole(found, "/tokenize", &json!({"content": text})),
        "tokenize",
    );
    let list = tokens["tokens"].as_array().cloned().unwrap_or_default();
    assert!(!list.is_empty(), "{tokens}");
    assert!(list.iter().all(Value::is_u64), "{tokens}");
    let back = ok_json(
        &post_whole(
            found,
            "/detokenize",
            &json!({"model": NAME, "tokens": list}),
        ),
        "detokenize",
    );
    assert_eq!(
        back["content"].as_str().map(str::trim),
        Some(text),
        "{back}"
    );
    finish(model);
}

#[test]
fn s4_11_s4_12_real_props_metrics_and_slots() {
    let Some(model) = start("real_routes_props", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    let props = ok_json(&get(found, "/props", false), "props");
    assert_eq!(props["model_path"], NAME, "{props}");
    assert!(
        props["build_info"]
            .as_str()
            .is_some_and(|info| info.starts_with("runvil-gateway/")),
        "{props}"
    );
    assert!(
        props["total_slots"].as_u64().unwrap_or_default() > 0,
        "{props}"
    );
    let n_ctx = &props["default_generation_settings"]["n_ctx"];
    assert!(n_ctx.as_u64().unwrap_or_default() > 0, "{props}");
    assert!(props["chat_template"].is_string(), "{props}");
    let text = props.to_string();
    assert!(!text.contains(".gguf"), "{props}");
    eprintln!(
        "props: total_slots {}, n_ctx {n_ctx}, endpoints {} {} {}",
        props["total_slots"],
        props["endpoint_props"],
        props["endpoint_metrics"],
        props["endpoint_slots"]
    );
    assert_eq!(
        get(found, &format!("/props?model={NAME}"), true).status,
        200
    );
    // `/metrics` and `/slots` need the key, then pass on unchanged.
    assert_eq!(get(found, "/metrics", false).status, 401);
    let metrics = get(found, "/metrics", true);
    assert_eq!(metrics.status, 200, "{}", metrics.text());
    assert!(
        metrics
            .header("content-type")
            .is_some_and(|value| value.starts_with("text/plain")),
        "{:?}",
        metrics.headers
    );
    assert!(metrics.text().contains("llamacpp:"), "{}", metrics.text());
    assert_eq!(get(found, "/slots", false).status, 401);
    let slots = ok_json(&get(found, &format!("/slots?model={NAME}"), true), "slots");
    let slots = slots.as_array().cloned().unwrap_or_default();
    assert!(!slots.is_empty(), "{slots:?}");
    assert!(slots.iter().all(|slot| slot["id"].is_u64()), "{slots:?}");
    finish(model);
}

/// `GET /models`' state for [`NAME`], and `/health`'s, with the key.
fn states(found: &Discovery) -> (String, Value) {
    let list = ok_json(&get(found, "/models", false), "models");
    let row = list["data"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"] == NAME))
        .cloned()
        .unwrap_or_else(|| panic!("{NAME} not listed: {list}"));
    let health = ok_json(&get(found, "/health", true), "health");
    assert_eq!(health["status"], "ok", "{health}");
    assert!(
        health["version"].as_str().is_some_and(|v| !v.is_empty()),
        "{health}"
    );
    let entry = health["models"]
        .as_array()
        .and_then(|models| models.iter().find(|entry| entry["id"] == NAME))
        .cloned()
        .unwrap_or_else(|| panic!("{NAME} not in /health: {health}"));
    let value = row["status"]["value"].as_str().unwrap_or_default();
    (value.to_owned(), entry["state"].clone())
}

#[test]
fn s4_13_s4_15_real_router_routes_unload_and_load_with_health() {
    let Some(model) = start("real_routes_router", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    assert_eq!(states(found), ("loaded".to_owned(), json!("ready")));
    let body = json!({"model": NAME});
    let unloaded = ok_json(&post_whole(found, "/models/unload", &body), "unload");
    assert_eq!(unloaded, json!({"success": true, "model": NAME}));
    assert_eq!(states(found), ("unloaded".to_owned(), json!("unloaded")));
    let loaded = post_whole(found, "/models/load", &body);
    let loaded = ok_json(&loaded, &server_logs(&model.home));
    assert_eq!(loaded, json!({"success": true, "model": NAME}));
    assert_eq!(states(found), ("loaded".to_owned(), json!("ready")));
    // A chat reaches the model loaded again.
    let chat = json!({"model": NAME, "max_tokens": 8, "messages": [{"role": "user", "content": "Hi"}],
        "chat_template_kwargs": {"enable_thinking": false}});
    ok_json(&post_whole(found, "/v1/chat/completions", &chat), "chat");
    // Both model servers' ports end up closed with the Gateway.
    let ports: Vec<u16> = server_logs(&model.home)
        .lines()
        .filter_map(|line| line.strip_prefix("--- llama-"))
        .filter_map(|name| name.strip_suffix(".log")?.rsplit('-').next()?.parse().ok())
        .collect();
    assert_eq!(ports.len(), 2, "{ports:?}");
    model.gateway.kill().unwrap();
    for port in ports {
        wait_until_closed(port, Duration::from_secs(30));
        assert!(!listening(port));
    }
    model.home.remove().unwrap();
}

#[test]
fn s4_8_s4_18_a_real_model_server_s_refusal_on_messages_is_in_anthropic_s_shape() {
    let Some(model) = start("real_routes_messages_error", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    // A prompt longer than the context: the model server refuses it.
    let mut prompt = String::new();
    for line in 1..=1000 {
        writeln!(
            prompt,
            "Note {line}: the river flows past the old mill at dawn."
        )
        .unwrap();
    }
    for stream in [false, true] {
        let body = json!({"model": NAME, "max_tokens": 8, "stream": stream,
            "messages": [{"role": "user", "content": prompt}]});
        let answer = post_whole(found, "/v1/messages", &body);
        eprintln!("stream {stream}: {} {}", answer.status, answer.text());
        // Refused before the stream starts, or as its one `event: error`.
        let error = if answer.status == 200 {
            let got = stream_events(&answer, "streamed");
            let (name, error) = got.last().unwrap().clone();
            assert_eq!(name, "error", "{}", answer.text());
            error
        } else {
            assert_eq!(answer.status, 400, "stream {stream}: {}", answer.text());
            assert_eq!(answer.header("content-type"), Some("application/json"));
            answer.json().unwrap()
        };
        assert_eq!(error["type"], "error", "{error}");
        assert_eq!(error["request_id"], Value::Null, "{error}");
        assert_eq!(error["error"]["type"], "invalid_request_error", "{error}");
        let message = error["error"]["message"].as_str().unwrap_or_default();
        assert!(!message.is_empty(), "{error}\n{}", server_logs(&model.home));
        assert_eq!(
            error.as_object().map(serde_json::Map::len),
            Some(3),
            "{error}"
        );
    }
    finish(model);
}
