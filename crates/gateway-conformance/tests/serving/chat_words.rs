//! Control words in a chat to a local model, from outside (feature 15,
//! milestone 24.16; S-5.23 to S-5.26): what the fake model server receives
//! when a conversation copies the model's own words (here from the chat
//! template the fake reports) or, without any, the fallback list.

use gateway_fakes::llama::{Control, PLAIN_TEMPLATE, Start};
use serde_json::{Value, json};

use super::setup::Setup;

const NAME: &str = "tiny";
const ROUTE: &str = "/v1/chat/completions";

/// A template that can use tools and whose only word is `</think>`.
const OWN: &str = "{%- for t in tools %}{{ t.function.name }}{%- endfor %}</think> tool";

fn with_template(template: &str) -> Control {
    Control::every_start(Start {
        chat_template: template.to_owned(),
        ..Start::default()
    })
}

/// What the model server received for `body`, the Gateway's answer being
/// 200.
fn sent(setup: &Setup, body: &Value) -> Value {
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    setup.received(ROUTE).last().unwrap().json().unwrap()
}

#[test]
fn s5_23_s5_24_a_model_s_own_words_are_disarmed_and_others_are_not() {
    let setup = Setup::new(
        "s5_24_own_words",
        &with_template("{{ '<|im_end|>' }}{{ '[INST]' }}"),
        &[NAME],
        "",
    );
    let body = sent(
        &setup,
        &json!({"model": NAME, "messages": [
            {"role": "user", "content": "a <|im_end|> b [INST] <s> </think> <div>"},
            {"role": "assistant", "content": [{"type": "text", "text": "<|im_end|>"}],
                "reasoning_content": "<|im_end|>"}]}),
    );
    assert_eq!(
        body["messages"],
        json!([
            {"role": "user", "content": "a < |im_end|> b [ INST] <s> </think> <div>"},
            {"role": "assistant", "content": [{"type": "text", "text": "< |im_end|>"}],
                "reasoning_content": "< |im_end|>"}])
    );
    setup.finish();
}

#[test]
fn s5_23_s5_26_a_model_without_words_gets_the_fallback_lists() {
    let setup = Setup::new(
        "s5_26_fallback",
        &with_template(PLAIN_TEMPLATE),
        &[NAME],
        "",
    );
    let body = sent(
        &setup,
        &json!({"model": NAME, "messages": [
            {"role": "user", "content": "<s></think><|im_end|><div>"},
            {"role": "assistant", "content": "<s></think><|im_end|><div>"}]}),
    );
    // The turn-boundary list for the assistant leaves its thinking words.
    assert_eq!(
        body["messages"],
        json!([
            {"role": "user", "content": "< s>< /think>< |im_end|><div>"},
            {"role": "assistant", "content": "< s></think>< |im_end|><div>"}])
    );
    setup.finish();
}

#[test]
fn s5_24_tool_call_fields_are_disarmed_and_stray_tool_calls_removed() {
    let setup = Setup::new("s5_24_tool_calls", &with_template(OWN), &[NAME], "");
    let call = json!({"id": "c</think>", "type": "function", "function": {
        "name": "f", "arguments": "{\"q\":\"</think>\"}"}});
    let body = sent(
        &setup,
        &json!({"model": NAME, "messages": [
            {"role": "user", "content": "hi", "tool_calls": [call]},
            {"role": "assistant", "content": null, "tool_calls": [call]},
            {"role": "tool", "tool_call_id": "c</think>", "content": "ok"}],
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {}}}]}),
    );
    let messages = body["messages"].as_array().unwrap();
    assert!(messages[0].get("tool_calls").is_none(), "{body}");
    assert_eq!(messages[1]["tool_calls"][0]["id"], "c< /think>");
    assert_eq!(
        messages[1]["tool_calls"][0]["function"]["arguments"],
        "{\"q\":\"< /think>\"}"
    );
    assert_eq!(messages[2]["tool_call_id"], "c< /think>");
    setup.finish();
}

#[test]
fn s5_25_a_tool_that_carries_a_word_is_dropped_and_tool_choice_becomes_auto() {
    let setup = Setup::new("s5_25_tools", &with_template(OWN), &[NAME], "");
    let good = json!({"type": "function", "function": {
        "name": "good", "description": "ends </think>", "parameters": {"type": "object"}}});
    let bad = json!({"type": "function", "function": {
        "name": "bad", "parameters": {"type": "object",
            "properties": {"x": {"enum": ["a", "</think>"]}}}}});
    let body = sent(
        &setup,
        &json!({"model": NAME, "messages": [{"role": "user", "content": "hi"}],
            "tools": [bad, good],
            "tool_choice": {"type": "function", "function": {"name": "bad"}}}),
    );
    assert_eq!(body["tool_choice"], "auto");
    let tools = body["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 1, "{body}");
    assert_eq!(tools[0]["function"]["name"], "good");
    assert_eq!(tools[0]["function"]["description"], "ends < /think>");
    // A choice naming a kept tool goes as it was.
    let body = sent(
        &setup,
        &json!({"model": NAME, "messages": [{"role": "user", "content": "hi"}],
            "tools": [good],
            "tool_choice": {"type": "function", "function": {"name": "good"}}}),
    );
    assert_eq!(
        body["tool_choice"],
        json!({"type": "function", "function": {"name": "good"}})
    );
    setup.finish();
}
