//! The Harness client suite (C-17.1, layer 2): Runvil's real chat client,
//! `harness-gateway-client` at the pinned commit, driven against the built
//! Gateway with the fake llama-server behind it. Rounds that go through
//! (C-4.1, C-4.2), a long wait covered by keep-alives (C-4.5) and the model
//! list (C-5.1, C-5.2); errors are in `harness_errors`.

use std::future::Future;
use std::num::{NonZeroU32, NonZeroU64};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gateway_conformance::discovery::Discovery;
use gateway_fakes::llama::{self, Control, Hold, Reply, Start, ToolCallReply};
use harness_gateway_client::{
    GatewayBroker, GatewayChat, GatewayEndpoint, SecretString, StreamDelta, fetch_model_catalog,
};
use runvil::harness::InferenceBroker as _;
use runvil::model::{
    Completion, CompletionOptions, CompletionResult, Message, ModelBinding, ModelId,
    ModelInvocation, ThinkingMode,
};
use serde_json::Value;

use super::chat::{chats, ready_model};
use super::tests::{NAME, finish, get, launch, setup, wait_for_list, wait_for_log, wait_until};

/// Runs `future` to its end on a runtime of its own.
pub(super) fn block_on<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

/// The Gateway's API root, as Workshop hands it to the client.
pub(super) fn api_root(found: &Discovery) -> String {
    format!("http://127.0.0.1:{}/v1", found.port)
}

/// The real client, keyed with the Gateway's key.
pub(super) fn client(found: &Discovery) -> GatewayChat {
    GatewayChat::new(
        GatewayEndpoint::new(&api_root(found)).unwrap(),
        SecretString::new(found.api_key.clone()).unwrap(),
    )
}

/// One round of `messages` on `client`; the completion or its error, and
/// every piece handed to the callback.
pub(super) fn round(
    client: &GatewayChat,
    messages: &[Message],
    options: &CompletionOptions,
) -> (Result<Completion, runvil::Error>, Vec<StreamDelta>) {
    let pieces = Mutex::new(Vec::new());
    let result = block_on(client.complete(messages, None, options, |piece| {
        pieces.lock().unwrap().push(piece);
    }));
    (result, pieces.into_inner().unwrap())
}

/// The text of the pieces that `keep` picks.
fn joined(pieces: &[StreamDelta], keep: fn(&StreamDelta) -> Option<&str>) -> String {
    pieces.iter().filter_map(keep).collect()
}

fn text(piece: &StreamDelta) -> Option<&str> {
    match piece {
        StreamDelta::Text(text) => Some(text),
        _ => None,
    }
}

fn reasoning(piece: &StreamDelta) -> Option<&str> {
    match piece {
        StreamDelta::Reasoning(text) => Some(text),
        _ => None,
    }
}

/// The body of the last chat the fake received.
fn last_chat(setup: &super::tests::Setup) -> Value {
    chats(setup).last().unwrap().json().unwrap()
}

#[test]
fn c17_1_c4_1_c4_2_s6_13_a_streamed_round_with_thinking_comes_back_whole() {
    let reply = Reply {
        content: "Hello there friend.".to_owned(),
        reasoning: Some("Let me think about it.".to_owned()),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("harness_streamed_round", reply, "");
    let client = client(&found);
    let messages = [
        Message::user("Say hello."),
        Message::assistant("Hi."),
        Message::tool("call_0", "tool output"),
        Message::user("Again."),
    ];
    let options = CompletionOptions::new(NAME).with_thinking(true);
    let (completion, pieces) = round(&client, &messages, &options);
    let completion = completion.unwrap();
    assert_eq!(
        completion.result(),
        &CompletionResult::Text("Hello there friend.".to_owned())
    );
    assert_eq!(
        completion.reasoning_content(),
        Some("Let me think about it.")
    );
    assert_eq!(completion.finish_reason(), Some("stop"));
    assert_eq!(completion.model(), NAME);
    // Each piece reached the callback as it came, reasoning kept apart.
    assert_eq!(joined(&pieces, text), "Hello there friend.");
    assert_eq!(joined(&pieces, reasoning), "Let me think about it.");
    assert!(pieces.len() >= 6, "{pieces:?}");
    // The model server got the client's request (C-4.1).
    let body = last_chat(&setup);
    assert_eq!(body["model"], NAME);
    assert_eq!(body["stream"], true);
    assert_eq!(body["stream_options"]["include_usage"], true);
    assert_eq!(body["chat_template_kwargs"]["enable_thinking"], true);
    assert_eq!(body["messages"].as_array().unwrap().len(), 4);
    assert_eq!(body["messages"][2]["role"], "tool");
    assert_eq!(body["messages"][2]["tool_call_id"], "call_0");
    // Thinking switched off: no reasoning comes back (S-6.13).
    let options = CompletionOptions::new(NAME).with_thinking(false);
    let (completion, pieces) = round(&client, &[Message::user("Hello.")], &options);
    let completion = completion.unwrap();
    assert_eq!(completion.reasoning_content(), None);
    assert_eq!(joined(&pieces, reasoning), "");
    assert_eq!(
        last_chat(&setup)["chat_template_kwargs"]["enable_thinking"],
        false
    );
    finish(setup, gateway);
}

#[test]
fn c17_1_c4_2_tool_calls_come_back_as_the_clients_tool_calls() {
    let reply = Reply {
        content: String::new(),
        tool_calls: vec![
            ToolCallReply {
                id: "call_1".to_owned(),
                name: "read_file".to_owned(),
                arguments: r#"{"path": "notes.txt"}"#.to_owned(),
            },
            ToolCallReply {
                id: "call_2".to_owned(),
                name: "list_dir".to_owned(),
                arguments: r#"{"path": ".", "depth": 2}"#.to_owned(),
            },
        ],
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("harness_tool_calls", reply, "");
    let options = CompletionOptions::new(NAME).with_thinking(false);
    let (completion, _) = round(&client(&found), &[Message::user("Read it.")], &options);
    let completion = completion.unwrap();
    assert_eq!(completion.finish_reason(), Some("tool_calls"));
    let CompletionResult::ToolCalls(calls) = completion.result() else {
        panic!("not tool calls: {:?}", completion.result());
    };
    let seen: Vec<(&str, &str, Value)> = calls
        .iter()
        .map(|call| {
            let arguments = serde_json::from_str(&call.arguments().to_json_string()).unwrap();
            (call.id(), call.name(), arguments)
        })
        .collect();
    assert_eq!(
        seen,
        [
            (
                "call_1",
                "read_file",
                serde_json::json!({"path": "notes.txt"})
            ),
            (
                "call_2",
                "list_dir",
                serde_json::json!({"path": ".", "depth": 2})
            ),
        ]
    );
    finish(setup, gateway);
}

#[test]
fn c17_1_c4_5_a_long_wait_is_covered_by_keep_alives() {
    // The model server holds its reply well past the client's wait for
    // each next piece; the Gateway's keep-alives (every second) keep the
    // round alive until the reply comes.
    let reply = Reply {
        hold: Some(Hold::BeforeHeaders),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model(
        "harness_long_wait",
        reply,
        "[timeouts]\nkeepalive_seconds = 1\n",
    );
    let receive = Duration::from_secs(4);
    let client = client(&found).with_request_limits(receive, NonZeroU64::new(16 << 20).unwrap());
    let state = setup.state.clone();
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(receive * 2 + Duration::from_secs(1));
        llama::release(&state).unwrap();
    });
    let options = CompletionOptions::new(NAME).with_thinking(false);
    let (completion, _) = round(&client, &[Message::user("Take your time.")], &options);
    releaser.join().unwrap();
    assert_eq!(
        completion.unwrap().result(),
        &CompletionResult::Text("Hello from the fake llama-server.".to_owned())
    );
    finish(setup, gateway);
}

#[test]
fn c17_1_c5_1_c5_2_the_model_list_reads_as_the_clients_catalog() {
    let control = Control {
        starts: vec![
            Start::default(),
            Start {
                chat_template: llama::PLAIN_TEMPLATE.to_owned(),
                ..Start::default()
            },
            // Its context is unknown: once it is ready the Gateway leaves it
            // out, so the client never sees an entry without one (C-5.2).
            Start {
                context: 0,
                ..Start::default()
            },
        ],
        ..Control::default()
    };
    let setup = setup(
        "harness_model_list",
        &control,
        &[
            (NAME, ""),
            ("told", "context = 2048\nthinking = \"always\"\n"),
            ("unknown", ""),
        ],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME, "told"]);
    // "unknown" has settled: ready, no longer loading, and left out.
    wait_for_log(
        &setup.home,
        "model \"unknown\": its context is unknown, so /v1/models does not list it",
    );
    wait_until("no model loading", || {
        let status = get(&found, "/admin/status");
        (status["loading_models"] == serde_json::json!([])).then_some(())
    });
    let catalog = block_on(fetch_model_catalog(&api_root(&found), &found.api_key)).unwrap();
    let seen: Vec<(&str, &str, u32, ThinkingMode)> = catalog
        .models()
        .iter()
        .map(|model| {
            (
                model.id().name(),
                model.description(),
                model.context().get(),
                model.thinking(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (NAME, "", 4096, ThinkingMode::Switchable),
            ("told", "", 2048, ThinkingMode::Always),
        ]
    );
    // The broker Workshop's agents use lists the same, and runs a round.
    let broker = GatewayBroker::new(
        GatewayEndpoint::new(&api_root(&found)).unwrap(),
        SecretString::new(found.api_key.clone()).unwrap(),
    );
    assert_eq!(block_on(broker.models()).unwrap(), catalog);
    let binding = ModelBinding::new(
        "writer",
        "the round's model",
        ModelId::gateway("told").unwrap(),
        ModelInvocation::new(),
        NonZeroU32::new(2048).unwrap(),
    );
    let pieces = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&pieces);
    let completion = block_on(broker.chat_streaming(
        binding,
        vec![Message::user("Hello.")],
        Vec::new(),
        CompletionOptions::new("told"),
        Arc::new(move |piece| {
            if let StreamDelta::Text(text) = piece {
                sink.lock().unwrap().push_str(&text);
            }
        }),
    ))
    .unwrap();
    assert_eq!(
        completion.result(),
        &CompletionResult::Text("Hello from the fake llama-server.".to_owned())
    );
    assert_eq!(*pieces.lock().unwrap(), "Hello from the fake llama-server.");
    finish(setup, gateway);
}
