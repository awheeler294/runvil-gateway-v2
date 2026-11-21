//! Chats with the fake llama-server: canned replies, holding, crashing and
//! errors.

use std::time::Duration;

use gateway_fakes::llama::{self, BackendError, Control, Hold, Reply, Start, StreamError};
use serde_json::{Value, json};

use crate::harness::{Installed, Running, events, eventually};

fn with_reply(reply: Reply) -> Control {
    Control::every_start(Start {
        reply,
        ..Start::default()
    })
}

fn chat_body(stream: bool) -> Value {
    json!({"model": "test-model", "stream": stream, "messages": [{"role": "user", "content": "hi"}]})
}

async fn started(test: &str, control: &Control) -> (Installed, Running) {
    let fake = Installed::new(test, control);
    let running = fake.start(&[]);
    running.wait_ready().await;
    (fake, running)
}

#[tokio::test]
async fn answers_plain_and_streamed_chats() {
    let control = with_reply(Reply {
        content: "One two three.".to_owned(),
        reasoning: Some("Let me think.".to_owned()),
        ..Reply::default()
    });
    let (fake, running) = started("chats", &control).await;

    let plain: Value =
        serde_json::from_str(&running.chat(chat_body(false)).await.text().await.unwrap()).unwrap();
    assert_eq!(plain["object"], "chat.completion");
    assert_eq!(plain["model"], "test-model");
    assert_eq!(plain["choices"][0]["message"]["content"], "One two three.");
    assert_eq!(
        plain["choices"][0]["message"]["reasoning_content"],
        "Let me think."
    );
    assert_eq!(plain["choices"][0]["finish_reason"], "stop");

    let mut body = chat_body(true);
    body["stream_options"] = json!({"include_usage": true});
    let response = running.chat(body).await;
    assert_eq!(
        response.headers()["content-type"].to_str().unwrap(),
        "text/event-stream"
    );
    let events = events(&response.text().await.unwrap());
    assert_eq!(events.last().map(String::as_str), Some("[DONE]"));
    let chunks: Vec<Value> = events[..events.len() - 1]
        .iter()
        .map(|event| serde_json::from_str(event).unwrap())
        .collect();
    let text: String = chunks
        .iter()
        .filter_map(|chunk| chunk["choices"][0]["delta"]["content"].as_str())
        .collect();
    let reasoning: String = chunks
        .iter()
        .filter_map(|chunk| chunk["choices"][0]["delta"]["reasoning_content"].as_str())
        .collect();
    assert_eq!(text, "One two three.");
    assert_eq!(reasoning, "Let me think.");
    assert!(chunks.last().unwrap()["usage"]["total_tokens"].is_u64());

    let mut quiet = chat_body(false);
    quiet["chat_template_kwargs"] = json!({"enable_thinking": false});
    let plain: Value =
        serde_json::from_str(&running.chat(quiet).await.text().await.unwrap()).unwrap();
    assert!(plain["choices"][0]["message"]["reasoning_content"].is_null());

    let recorded = llama::requests(&fake.state).unwrap();
    let chats: Vec<_> = recorded
        .iter()
        .filter(|request| request.path() == "/v1/chat/completions")
        .collect();
    assert_eq!(chats.len(), 3);
    assert_eq!(
        chats[2].json().unwrap()["chat_template_kwargs"]["enable_thinking"],
        false
    );
    running.stop();
    fake.remove();
}

#[tokio::test]
async fn holds_a_streamed_reply_until_released() {
    let control = with_reply(Reply {
        hold: Some(Hold::AfterChunks(2)),
        ..Reply::default()
    });
    let (fake, running) = started("hold-stream", &control).await;
    let mut response = running.chat(chat_body(true)).await;
    let mut received = String::new();
    while events(&received).len() < 2 {
        received.push_str(&String::from_utf8_lossy(
            &response.chunk().await.unwrap().unwrap(),
        ));
    }
    assert_eq!(events(&received).len(), 2);
    let more = tokio::time::timeout(Duration::from_millis(300), response.chunk()).await;
    assert!(more.is_err(), "the reply went on before it was released");
    llama::release(&fake.state).unwrap();
    while let Some(chunk) = response.chunk().await.unwrap() {
        received.push_str(&String::from_utf8_lossy(&chunk));
    }
    assert_eq!(events(&received).last().map(String::as_str), Some("[DONE]"));
    running.stop();
    fake.remove();
}

#[tokio::test]
async fn holds_a_reply_before_its_headers_until_released() {
    let control = with_reply(Reply {
        hold: Some(Hold::BeforeHeaders),
        ..Reply::default()
    });
    let (fake, running) = started("hold-headers", &control).await;
    let pending = tokio::spawn({
        let url = running.url("/v1/chat/completions");
        async move {
            crate::harness::client()
                .post(url)
                .bearer_auth(crate::harness::KEY)
                .body(chat_body(false).to_string())
                .send()
                .await
                .unwrap()
                .status()
                .as_u16()
        }
    });
    let state = fake.state.clone();
    eventually("the chat to arrive", || {
        llama::requests(&state)
            .unwrap()
            .iter()
            .any(|request| request.path() == "/v1/chat/completions")
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!pending.is_finished(), "answered before it was released");
    llama::release(&fake.state).unwrap();
    assert_eq!(pending.await.unwrap(), 200);
    running.stop();
    fake.remove();
}

#[tokio::test]
async fn crashes_in_the_middle_of_a_reply() {
    let control = with_reply(Reply {
        crash_after_chunks: Some(2),
        ..Reply::default()
    });
    let (fake, mut running) = started("crash-mid-reply", &control).await;
    let mut response = running.chat(chat_body(true)).await;
    let mut received = String::new();
    let broke = loop {
        match response.chunk().await {
            Ok(Some(chunk)) => received.push_str(&String::from_utf8_lossy(&chunk)),
            Ok(None) => break false,
            Err(_) => break true,
        }
    };
    assert_eq!(events(&received).len(), 2, "{received}");
    assert!(!received.contains("[DONE]"));
    let status = running.process.wait(Duration::from_secs(30)).unwrap();
    assert_eq!(status.code(), Some(i32::from(llama::CRASH_CODE)));
    assert!(
        broke,
        "the stream ended cleanly instead of breaking: {received}"
    );
    running.stop();
    fake.remove();
}

#[tokio::test]
async fn answers_backend_errors_before_and_during_a_stream() {
    let error = json!({
        "code": 400,
        "message": "request (9000 tokens) exceeds the available context size (4096 tokens)",
        "type": "exceed_context_size_error",
        "n_prompt_tokens": 9000,
        "n_ctx": 4096,
    });
    let control = with_reply(Reply {
        error: Some(BackendError {
            status: 400,
            error: error.clone(),
        }),
        ..Reply::default()
    });
    let (fake, running) = started("backend-error", &control).await;
    let response = running.chat(chat_body(true)).await;
    assert_eq!(response.status().as_u16(), 400);
    let body: Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
    assert_eq!(body, json!({"error": error}));
    running.stop();
    fake.remove();

    let overloaded = BackendError::new(500, "server_error", "the server is overloaded");
    let control = with_reply(Reply {
        stream_error: Some(StreamError {
            after_chunks: 2,
            error: overloaded.error.clone(),
        }),
        ..Reply::default()
    });
    let (fake, running) = started("stream-error", &control).await;
    let events = events(&running.chat(chat_body(true)).await.text().await.unwrap());
    assert_eq!(events.len(), 3, "{events:?}");
    let last: Value = serde_json::from_str(&events[2]).unwrap();
    assert_eq!(last["error"]["message"], "the server is overloaded");
    assert_eq!(last["error"]["code"], 500);
    running.stop();
    fake.remove();
}

#[tokio::test]
async fn sends_slow_chunks() {
    let control = with_reply(Reply {
        content: "a b c d".to_owned(),
        chunk_delay_ms: 100,
        ..Reply::default()
    });
    let (fake, running) = started("slow-chunks", &control).await;
    let started = std::time::Instant::now();
    let events = events(&running.chat(chat_body(true)).await.text().await.unwrap());
    // Seven events (role, four words, finish, [DONE]); six pauses.
    assert_eq!(events.len(), 7);
    assert!(started.elapsed() >= Duration::from_millis(600));
    running.stop();
    fake.remove();
}

#[tokio::test]
async fn sends_lead_in_events_before_the_first_chunk() {
    let control = with_reply(Reply {
        content: "a".to_owned(),
        lead_in: vec![
            ": processing".to_owned(),
            r#"data: {"choices":[],"prompt_progress":{"processed":5}}"#.to_owned(),
        ],
        lead_in_delay_ms: 150,
        ..Reply::default()
    });
    let (fake, running) = started("lead-in", &control).await;
    let started = std::time::Instant::now();
    let body = running.chat(chat_body(true)).await.text().await.unwrap();
    // Two lead-in events and the first chunk, each after its pause.
    assert!(started.elapsed() >= Duration::from_millis(450));
    assert!(
        body.starts_with(
            ": processing\n\ndata: {\"choices\":[],\"prompt_progress\":{\"processed\":5}}\n\ndata: {"
        ),
        "{body}"
    );
    assert!(body.ends_with("data: [DONE]\n\n"), "{body}");
    running.stop();
    fake.remove();
}

#[tokio::test]
async fn crashes_instead_of_a_plain_reply() {
    let control = with_reply(Reply {
        crash_after_chunks: Some(0),
        ..Reply::default()
    });
    let (fake, mut running) = started("crash-plain", &control).await;
    let answer = crate::harness::client()
        .post(running.url("/v1/chat/completions"))
        .bearer_auth(crate::harness::KEY)
        .body(chat_body(false).to_string())
        .send()
        .await;
    assert!(answer.is_err(), "a plain reply came: {answer:?}");
    let status = running.process.wait(Duration::from_secs(30)).unwrap();
    assert_eq!(status.code(), Some(i32::from(llama::CRASH_CODE)));
    running.stop();
    fake.remove();
}

#[tokio::test]
async fn ends_a_stream_without_done_when_told() {
    let control = with_reply(Reply {
        content: "a b".to_owned(),
        end_without_done: true,
        ..Reply::default()
    });
    let (fake, running) = started("no-done", &control).await;
    let response = running.chat(chat_body(true)).await;
    let body = response.text().await.unwrap();
    let events = events(&body);
    // The role, two words and the finish chunk; no [DONE], no error.
    assert_eq!(events.len(), 4, "{body}");
    assert!(!body.contains("[DONE]"));
    assert!(!body.contains("\"error\""));
    let last: Value = serde_json::from_str(&events[3]).unwrap();
    assert_eq!(last["choices"][0]["finish_reason"], "stop");
    running.stop();
    fake.remove();
}
