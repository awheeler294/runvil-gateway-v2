//! The body a chat to a local model sends, from outside (feature 15,
//! milestone 24.15; S-5.13 to S-5.15, S-5.17 to S-5.22): what the fake
//! model server receives, and a grammar error it answers with.

use std::collections::BTreeMap;

use gateway_fakes::llama::{BackendError, Control, Start};
use serde_json::{Value, json};

use super::setup::{Setup, error};

const NAME: &str = "tiny";
const ROUTE: &str = "/v1/chat/completions";

/// What the model server received for `body`, the Gateway's answer being
/// 200.
fn sent(setup: &Setup, body: &Value) -> Value {
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    setup.received(ROUTE).last().unwrap().json().unwrap()
}

#[test]
fn s5_13_s5_14_s5_15_the_body_is_built_from_the_fields_the_model_server_knows() {
    let setup = Setup::new(
        "s5_13_s5_14_s5_15_the_body",
        &Control::default(),
        &[NAME],
        "",
    );
    let body = sent(
        &setup,
        &json!({"model": NAME, "messages": [{"role": "user", "content": "hi"}],
            "temperature": 0.5, "user": "u", "n": 1, "grammar": "root ::= x",
            "cache_prompt": true, "made_up": 1, "max_completion_tokens": 50,
            "max_tokens": 70, "seed": 7}),
    );
    assert_eq!(
        body,
        json!({"model": NAME, "messages": [{"role": "user", "content": "hi"}],
            "temperature": 0.5, "max_tokens": 50, "seed": 7, "cache_prompt": false})
    );
    // No length: the context the model runs with (the fake's 4096); a
    // random seed adds no `cache_prompt`.
    let body = sent(
        &setup,
        &json!({"model": NAME, "messages": [{"role": "user", "content": "hi"}], "seed": -1}),
    );
    assert_eq!(body["max_tokens"], 4096);
    assert_eq!(body["seed"], -1);
    assert!(body.get("cache_prompt").is_none(), "{body}");
    setup.finish();
}

#[test]
fn s5_17_s5_18_s5_19_s5_21_s5_22_schemas_history_and_prefill_reach_the_model_server() {
    let setup = Setup::new(
        "s5_17_to_s5_22_the_body_parts",
        &Control::default(),
        &[NAME],
        "",
    );
    let tool = json!({"type": "function", "function": {"name": "f", "parameters": {
        "type": "object", "properties": {
            "code": {"type": "string", "pattern": "[a-z]", "maxLength": 5000},
            "o": {"type": "object", "properties": {"a": {}, "b": {}}}}}}});
    let body = sent(
        &setup,
        &json!({"model": NAME, "tools": [tool], "response_format": {"type": "json_object"},
            "messages": [{"role": "user", "content": "a"}, {"role": "user", "content": "b"},
                {"role": "assistant", "content": ""}]}),
    );
    let parameters = &body["tools"][0]["function"]["parameters"]["properties"];
    assert_eq!(parameters["code"], json!({"type": "string"}));
    assert!(parameters["o"]["anyOf"].is_array(), "{body}");
    // Callable tools: no `response_format`; a tool request keeps its turns.
    assert!(body.get("response_format").is_none(), "{body}");
    assert_eq!(body["messages"].as_array().unwrap().len(), 2);
    // A reply schema, system turns joined and first (a JSON reply keeps its
    // user turns apart).
    let body = sent(
        &setup,
        &json!({"model": NAME,
            "response_format": {"type": "json_schema", "schema": {"type": "string", "pattern": "x"}},
            "messages": [{"role": "user", "content": "a"}, {"role": "user", "content": "b"},
                {"role": "developer", "content": "d"}, {"role": "system", "content": "s"}]}),
    );
    assert_eq!(
        body["response_format"],
        json!({"type": "json_schema", "json_schema": {"schema": {"type": "string"}}})
    );
    assert_eq!(
        body["messages"],
        json!([{"role": "system", "content": "d\n\ns"},
            {"role": "user", "content": "a"}, {"role": "user", "content": "b"}])
    );
    // A started reply is continued.
    let body = sent(
        &setup,
        &json!({"model": NAME, "continue_final_message": true, "add_generation_prompt": true,
            "messages": [{"role": "user", "content": "q"},
                {"role": "assistant", "content": "The "}]}),
    );
    assert_eq!(body["continue_final_message"], true);
    assert_eq!(body["add_generation_prompt"], false);
    assert_eq!(body["messages"][1]["content"], "The ");
    setup.finish();
}

#[test]
fn s5_20_a_grammar_the_model_server_cannot_compile_gets_its_own_message() {
    let said = "The model couldn't compile a grammar for this request. A tool or response_format \
schema in it carries a constraint llama-server's grammar engine cannot compile, which does not \
depend on the model or quant. Update the Gateway, which drops the constraints known to break it, \
and report the schemas if it still fails.";
    let starts: Vec<Start> = [
        (400, "invalid_request_error", "failed to parse grammar: x"),
        (500, "server_error", "oops: failed to parse grammar"),
        (400, "invalid_request_error", "something else"),
    ]
    .iter()
    .map(|(status, kind, message)| Start {
        errors: [ROUTE, "/v1/completions"]
            .iter()
            .map(|path| {
                (
                    (*path).to_owned(),
                    BackendError::new(*status, kind, message),
                )
            })
            .collect::<BTreeMap<_, _>>(),
        ..Start::default()
    })
    .collect();
    let control = Control {
        starts,
        ..Control::default()
    };
    let names = ["g400", "g500", "other"];
    let setup = Setup::new("s5_20_the_grammar_error", &control, &names, "");
    let ask = |name: &str| {
        let body = json!({"model": name, "messages": [{"role": "user", "content": "hi"}]});
        error(&setup.post_whole(ROUTE, &body.to_string(), true))
    };
    assert_eq!(
        ask("g400"),
        (400, "upstream_client_error".to_owned(), said.to_owned())
    );
    assert_eq!(
        ask("g500"),
        (500, "upstream_error".to_owned(), said.to_owned())
    );
    assert_eq!(
        ask("other"),
        (
            400,
            "upstream_client_error".to_owned(),
            "something else".to_owned()
        )
    );
    // Only a chat completion gets it: old-style completions keep the model
    // server's own message.
    let body = json!({"model": "g400", "prompt": "hi"});
    let answer = setup.post_whole("/v1/completions", &body.to_string(), true);
    assert_eq!(error(&answer).2, "failed to parse grammar: x");
    // Streamed: the same answer.
    let body = json!({"model": "g400", "stream": true,
        "messages": [{"role": "user", "content": "hi"}]});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert!(answer.text().contains(said), "{}", answer.text());
    setup.finish();
}
