//! The checks on a chat to a local model, from outside (feature 15,
//! milestone 24.14; S-5.1, S-5.3, S-5.8 to S-5.12, C-11.3, S-16.5): each
//! refusal comes in the contract's envelope before anything is loaded or
//! sent to the model server, in S-5.1's order, for every caller, and a
//! model that is not a chat model is refused on every chat route.

use gateway_fakes::llama::{Control, PLAIN_TEMPLATE, Start};
use serde_json::{Value, json};

use super::setup::{Setup, error};

const NAME: &str = "tiny";
const RERANKER: &str = "tiny-rerank";
const ROUTE: &str = "/v1/chat/completions";

fn user() -> Value {
    json!([{"role": "user", "content": "hi"}])
}

/// A chat template that can use tools (S-5.12).
const TOOLS_TEMPLATE: &str = "{%- for t in tools %}{{ t.function.name }}{%- endfor %}{%- for message in messages %}{{- message.content }}{%- endfor %} tool";

fn tool() -> Value {
    json!({"type": "function", "function": {"name": "f", "parameters": {"type": "object"}}})
}

/// Chats each refused by one check, in S-5.1's order: the body, the status,
/// the code and a part of the message.
fn refused_cases() -> Vec<(Value, u16, &'static str, &'static str)> {
    vec![
        // `n` comes before the model (decisions 430 and 439).
        (
            json!({"model": "nope", "n": 0, "messages": user()}),
            400,
            "malformed_request",
            "n: must be at least 1",
        ),
        // The model comes before S-5.3's checks.
        (
            json!({"model": "nope", "stream": "x"}),
            404,
            "model_not_found",
            "",
        ),
        (
            json!({"model": NAME}),
            400,
            "malformed_request",
            "messages: required field is missing",
        ),
        (
            json!({"model": NAME, "messages": [{"role": "robot"}]}),
            400,
            "malformed_request",
            "messages.0.role: must be one of system, user, assistant, tool, developer",
        ),
        (
            json!({"model": NAME, "messages": user(), "stream": "maybe"}),
            400,
            "malformed_request",
            "stream: must be true or false",
        ),
        (
            json!({"model": NAME, "messages": [{"role": "system", "content": "s"}]}),
            400,
            "malformed_request",
            "At least one non-system message is required.",
        ),
        (
            json!({"model": NAME, "messages": user(),
                "tool_choice": {"type": "function", "function": {}}}),
            400,
            "malformed_request",
            "Invalid 'tool_choice': the forced function must have a 'name'.",
        ),
        (
            json!({"model": NAME, "messages": [{"role": "user", "content": [{"type": "file"}]}]}),
            400,
            "unsupported_parameter",
            "Message content parts of type 'file' are not supported.",
        ),
        (
            json!({"model": NAME, "messages": user(), "max_tokens": 0}),
            400,
            "malformed_request",
            "'max_tokens' must be at least 1.",
        ),
        (
            json!({"model": NAME, "messages": user(), "seed": 1.5}),
            400,
            "malformed_request",
            "'seed' must be an integer.",
        ),
        (
            json!({"model": NAME, "messages": user(), "logprobs": true}),
            400,
            "unsupported_parameter",
            "logprobs is not supported for chat completions.",
        ),
        (
            json!({"model": NAME, "messages": user(), "n": 2, "stream": true}),
            400,
            "unsupported_parameter",
            "n > 1 is not supported for streaming GGUF chat completions.",
        ),
        (
            json!({"model": NAME, "messages": user(), "n": 2,
                "response_format": {"type": "json_object"}}),
            400,
            "unsupported_parameter",
            "n > 1 is not supported for GGUF tool or response_format passthrough.",
        ),
    ]
}

#[test]
fn s5_1_s5_3_a_bad_chat_is_refused_in_order_before_anything_is_sent() {
    let setup = Setup::new(
        "s5_1_a_bad_chat_is_refused_in_order",
        &Control::default(),
        &[NAME],
        "",
    );
    let cases = refused_cases();
    // Keyless from this computer (S-3.2) and with the key: the same answer.
    for keyed in [false, true] {
        for (body, status, code, message) in &cases {
            let answer = setup.post_whole(ROUTE, &body.to_string(), keyed);
            let got = error(&answer);
            assert_eq!((got.0, got.1.as_str()), (*status, *code), "{body}");
            assert!(got.2.contains(message), "{body}: {}", got.2);
        }
    }
    // The `param` of S-5.3's refusals.
    let answer = setup.post_whole(ROUTE, &json!({"model": NAME}).to_string(), true);
    assert_eq!(answer.json().unwrap()["error"]["param"], "messages");
    assert!(setup.received(ROUTE).is_empty());
    // A good chat goes on, with its length and seed as sent.
    let body = json!({"model": NAME, "messages": user(), "max_tokens": 5, "seed": 3, "n": 1});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(setup.received(ROUTE).len(), 1);
    setup.finish();
}

#[test]
fn c11_3_s16_5_a_local_model_that_is_not_a_chat_model_is_refused_on_every_chat_route() {
    let setup = Setup::new(
        "c11_3_a_local_model_of_another_kind",
        &Control::default(),
        &[NAME, RERANKER],
        "",
    );
    let message =
        format!("The model `{RERANKER}` is a classifier model; this route needs a chat model.");
    let routes = [
        ROUTE,
        "/v1/completions",
        "/v1/responses",
        "/v1/messages",
        "/v1/messages/count_tokens",
    ];
    for route in routes {
        // The kind comes before the route's own checks: no `messages` here.
        let answer = setup.post_whole(route, &json!({"model": RERANKER}).to_string(), true);
        assert_eq!(answer.status, 400, "{route}: {}", answer.text());
        let body = answer.json().unwrap();
        assert_eq!(body["error"]["message"], message.as_str(), "{route}");
        if route.starts_with("/v1/messages") {
            assert_eq!(body["error"]["type"], "invalid_request_error");
        } else {
            assert_eq!(body["error"]["code"], "kind_mismatch", "{route}");
        }
        assert!(setup.received(route).is_empty(), "{route}");
    }
    // A chat model on the same route is not refused for its kind.
    let chat = json!({"model": NAME, "messages": user()});
    assert_eq!(setup.post_whole(ROUTE, &chat.to_string(), true).status, 200);
    setup.finish();
}

#[test]
fn s5_12_tools_are_refused_when_the_running_template_cannot_use_them() {
    let plain = Control::every_start(Start {
        chat_template: PLAIN_TEMPLATE.to_owned(),
        ..Start::default()
    });
    let setup = Setup::new("s5_12_tools_on_a_plain_template", &plain, &[NAME], "");
    let message = "Client-supplied tools or tool-call history require a GGUF chat template with tool-call support; the current model/template does not advertise tools.";
    let offered = json!({"model": NAME, "messages": user(), "tools": [tool()]});
    let history = json!({"model": NAME, "messages": [
        {"role": "user", "content": "hi"},
        {"role": "assistant", "content": null, "tool_calls": [
            {"id": "1", "type": "function", "function": {"name": "f", "arguments": "{}"}}]},
        {"role": "tool", "tool_call_id": "1", "content": "42"}]});
    for body in [offered, history] {
        let answer = setup.post_whole(ROUTE, &body.to_string(), true);
        assert_eq!(
            error(&answer),
            (400, "unsupported_parameter".to_owned(), message.to_owned())
        );
    }
    assert!(setup.received(ROUTE).is_empty());
    // Not offering them (`tool_choice` "none", an empty list) is fine.
    for body in [
        json!({"model": NAME, "messages": user(), "tools": [tool()], "tool_choice": "none"}),
        json!({"model": NAME, "messages": user(), "tools": []}),
    ] {
        assert_eq!(setup.post_whole(ROUTE, &body.to_string(), true).status, 200);
    }
    setup.finish();

    let tools = Control::every_start(Start {
        chat_template: TOOLS_TEMPLATE.to_owned(),
        ..Start::default()
    });
    let setup = Setup::new("s5_12_tools_on_a_template_with_tools", &tools, &[NAME], "");
    let body = json!({"model": NAME, "messages": user(), "tools": [tool()]});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(setup.received(ROUTE).len(), 1);
    setup.finish();
}
