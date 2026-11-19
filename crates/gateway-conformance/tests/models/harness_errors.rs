//! The Harness client suite (C-17.1, layer 2), errors: how Runvil's real
//! chat client classifies the Gateway's failures before a stream (C-4.4),
//! during one (C-4.3), and while a model is still loading (503), driven
//! against the built Gateway with the fake llama-server behind it.

use gateway_conformance::discovery::Discovery;
use gateway_fakes::llama::{self, BackendError, Control, Reply, Start, StreamError};
use harness_gateway_client::{GatewayChat, GatewayEndpoint, SecretString, fetch_model_catalog};
use runvil::ErrorCode;
use runvil::model::{CompletionOptions, Message};
use serde_json::json;

use super::chat::ready_model;
use super::harness_client::{api_root, block_on, client, round};
use super::tests::{NAME, finish, get, launch, setup, wait_for_list, wait_until};

/// The error code of one round to `NAME` on `client`.
fn code_of(client: &GatewayChat) -> (ErrorCode, String) {
    let options = CompletionOptions::new(NAME).with_thinking(false);
    let (result, _) = round(client, &[Message::user("Hello.")], &options);
    let error = result.unwrap_err();
    (error.code, error.message)
}

/// The error code of a round whose model server answers with `reply`.
fn code_for(test: &str, reply: Reply) -> (ErrorCode, String) {
    let (setup, gateway, found) = ready_model(test, reply, "");
    let code = code_of(&client(&found));
    finish(setup, gateway);
    code
}

fn refusing(status: u16, kind: &str, message: &str) -> Reply {
    Reply {
        error: Some(BackendError::new(status, kind, message)),
        ..Reply::default()
    }
}

#[test]
fn c17_1_c4_3_c4_4_errors_before_the_stream_are_classified_from_status_and_text() {
    let cases = [
        (
            "harness_overflow",
            refusing(
                400,
                "exceed_context_size_error",
                "the request exceeds the available context size, try increasing it",
            ),
            ErrorCode::ContextOverflow,
        ),
        (
            "harness_refused",
            refusing(
                400,
                "invalid_request_error",
                "blocked by the content policy",
            ),
            ErrorCode::Refused,
        ),
        (
            "harness_rejected",
            refusing(400, "invalid_request_error", "messages must not be empty"),
            ErrorCode::Rejected,
        ),
        (
            "harness_busy",
            refusing(503, "unavailable_error", "Loading model"),
            ErrorCode::Overloaded,
        ),
        (
            "harness_server_error",
            refusing(500, "server_error", "something broke"),
            ErrorCode::ServerError,
        ),
    ];
    for (test, reply, expected) in cases {
        let (code, message) = code_for(test, reply);
        assert_eq!(code, expected, "{test}: {message}");
    }
}

#[test]
fn c17_1_c4_4_c10_1_a_wrong_key_and_an_unknown_model_are_told_apart() {
    let (setup, gateway, found) = ready_model("harness_wrong_key", Reply::default(), "");
    let wrong = GatewayChat::new(
        GatewayEndpoint::new(&api_root(&found)).unwrap(),
        SecretString::new("not-the-key").unwrap(),
    );
    assert_eq!(code_of(&wrong).0, ErrorCode::Unavailable);
    let listed = block_on(fetch_model_catalog(&api_root(&found), "not-the-key"));
    assert_eq!(listed.unwrap_err().code, ErrorCode::Unavailable);
    // A model the Gateway does not know: 404, which the client rejects.
    let options = CompletionOptions::new("no-such-model");
    let (result, _) = round(&client(&found), &[Message::user("Hello.")], &options);
    let error = result.unwrap_err();
    assert_eq!(error.code, ErrorCode::Rejected, "{}", error.message);
    assert!(
        error.message.contains("model_not_found"),
        "{}",
        error.message
    );
    finish(setup, gateway);
}

/// A reply that streams two events, then the error event `message`.
fn failing_mid_stream(message: &str) -> Reply {
    Reply {
        stream_error: Some(StreamError {
            after_chunks: 2,
            error: json!({"code": 500, "message": message, "type": "server_error"}),
        }),
        ..Reply::default()
    }
}

#[test]
fn c17_1_c4_3_errors_during_the_stream_are_classified_from_their_text() {
    let cases = [
        (
            "harness_mid_overflow",
            failing_mid_stream("the context size was exceeded during generation"),
            ErrorCode::ContextOverflow,
        ),
        (
            "harness_mid_other",
            failing_mid_stream("the slot was lost"),
            ErrorCode::Transport,
        ),
        (
            "harness_mid_crash",
            Reply {
                crash_after_chunks: Some(2),
                ..Reply::default()
            },
            ErrorCode::Transport,
        ),
        (
            "harness_mid_no_done",
            Reply {
                end_without_done: true,
                ..Reply::default()
            },
            ErrorCode::Transport,
        ),
    ];
    for (test, reply, expected) in cases {
        let (code, message) = code_for(test, reply);
        assert_eq!(code, expected, "{test}: {message}");
    }
}

/// Waits until `/admin/status` shows `NAME` loading.
fn wait_until_loading(found: &Discovery) {
    wait_until("the model loading", || {
        let status = get(found, "/admin/status");
        (status["loading_models"] == json!([NAME])).then_some(())
    });
}

#[test]
fn c17_1_c4_4_c11_3_a_model_still_loading_is_overloaded_then_answers() {
    let control = Control::every_start(Start {
        load_until_released: true,
        ..Start::default()
    });
    let setup = setup("harness_loading", &control, &[(NAME, "")], "");
    let (gateway, found) = launch(&setup);
    wait_until_loading(&found);
    // 503 `model_loading`: the client reads it as overloaded, to try later.
    let (code, message) = code_of(&client(&found));
    assert_eq!(code, ErrorCode::Overloaded, "{message}");
    assert!(message.contains("model_loading"), "{message}");
    // The list holds only models that can answer now (C-5.1).
    let catalog = block_on(fetch_model_catalog(&api_root(&found), &found.api_key)).unwrap();
    assert!(catalog.models().is_empty());
    llama::release_load(&setup.state).unwrap();
    wait_for_list(&found, &[NAME]);
    let options = CompletionOptions::new(NAME).with_thinking(false);
    let (result, _) = round(&client(&found), &[Message::user("Hello.")], &options);
    assert!(result.is_ok(), "{result:?}");
    finish(setup, gateway);
}
