//! The clean-up of Claude Code's and Codex's requests to a local model, from
//! outside (feature 15, milestone 24.18; S-5.31, S-5.32 (key order is checked inside, where the JSON keeps it)): what the
//! fake model server receives on `/v1/messages`, its count and
//! `/v1/responses`, and the grammar error (S-5.20) in each route's shape.

use std::collections::BTreeMap;

use gateway_fakes::llama::{BackendError, Control, Start};
use serde_json::{Value, json};

use super::setup::Setup;

const NAME: &str = "tiny";
const MESSAGES: &str = "/v1/messages";
const COUNT: &str = "/v1/messages/count_tokens";
const RESPONSES: &str = "/v1/responses";

/// What the model server received on `route` for `body`, the Gateway's
/// answer being 200.
fn sent(setup: &Setup, route: &str, body: &Value) -> Value {
    let answer = setup.post_whole(route, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    setup.received(route).last().unwrap().json().unwrap()
}

#[test]
fn s5_32_s5_31_a_messages_request_and_its_count_are_cleaned_up() {
    let setup = Setup::new("s5_32_messages", &Control::default(), &[NAME], "");
    let request = json!({"model": NAME, "max_tokens": 5, "system": "s </think>",
        "grammar": "root ::= x", "made_up": 1, "tool_call_retry": 2,
        "messages": [{"role": "user", "content": "a </think>"},
            {"role": "user", "content": "b"}, {"role": "assistant", "content": ""}],
        "tools": [{"name": "f", "input_schema": {"type": "object",
            "properties": {"z": {"type": "string", "pattern": "a+"}, "a": {"type": "integer"}}}}]});
    let expected = json!({"model": NAME, "max_tokens": 5, "system": "s < /think>",
        "messages": [{"role": "user", "content": "a < /think>"},
            {"role": "user", "content": "b"}],
        "tools": [{"name": "f", "input_schema": {"type": "object",
            "properties": {"z": {"type": "string"}, "a": {"type": "integer"}}}}]});
    for route in [MESSAGES, COUNT] {
        let body = sent(&setup, route, &request);
        assert_eq!(body, expected, "{route}");
    }
    setup.finish();
}

#[test]
fn s5_32_s5_31_a_responses_request_is_cleaned_up() {
    let setup = Setup::new("s5_32_responses", &Control::default(), &[NAME], "");
    let body = sent(
        &setup,
        RESPONSES,
        &json!({"model": NAME, "instructions": "i </think>", "n": 2, "made_up": 1,
            "input": [{"role": "user", "content": [{"type": "input_text", "text": "u </think>"}]}],
            "text": {"format": {"type": "json_schema", "name": "n", "schema": {"type": "object",
                "properties": {"z": {"type": "string", "pattern": "a+"}}}}}}),
    );
    assert_eq!(
        body,
        json!({"model": NAME, "instructions": "i < /think>",
            "input": [{"role": "user", "content": [{"type": "input_text", "text": "u < /think>"}]}],
            "text": {"format": {"type": "json_schema", "name": "n", "schema": {"type": "object",
                "properties": {"z": {"type": "string"}}}}}})
    );
    setup.finish();
}

#[test]
fn s5_32_s5_20_a_grammar_error_has_its_message_in_each_routes_shape() {
    let said = "The model couldn't compile a grammar for this request. A tool or response_format \
schema in it carries a constraint llama-server's grammar engine cannot compile, which does not \
depend on the model or quant. Update the Gateway, which drops the constraints known to break it, \
and report the schemas if it still fails.";
    let errors = [MESSAGES, RESPONSES]
        .iter()
        .map(|path| {
            (
                (*path).to_owned(),
                BackendError::new(400, "invalid_request_error", "failed to parse grammar: x"),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let control = Control::every_start(Start {
        errors,
        ..Start::default()
    });
    let setup = Setup::new("s5_32_grammar", &control, &[NAME], "");
    let body = json!({"model": NAME, "max_tokens": 5,
        "messages": [{"role": "user", "content": "hi"}]});
    let answer = setup.post_whole(MESSAGES, &body.to_string(), true);
    assert_eq!(answer.status, 400);
    assert_eq!(answer.json().unwrap()["error"]["message"], said);
    let body = json!({"model": NAME, "input": "hi"});
    let answer = setup.post_whole(RESPONSES, &body.to_string(), true);
    assert_eq!(answer.status, 400);
    assert_eq!(answer.json().unwrap()["error"]["message"], said);
    setup.finish();
}
