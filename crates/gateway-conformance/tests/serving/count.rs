//! Counting a chat's tokens from outside (S-4.5, S-5.8's first check,
//! S-6.13's counting part): the fake llama-server's `/apply-template`
//! writes each message as `<role>:<text>;` and its `/tokenize` gives one
//! token per character, plus one with `add_special`.

use gateway_fakes::llama::{BackendError, Control, Start};
use serde_json::json;

use super::setup::{Setup, error};

const NAME: &str = "tiny";
const ROUTE: &str = "/v1/chat/completions/count_tokens";

#[test]
fn s4_5_s6_13_a_chat_is_counted_by_the_loaded_model() {
    let setup = Setup::new(
        "s4_5_s6_13_a_chat_is_counted_by_the_loaded_model",
        &Control::default(),
        &[NAME],
        "",
    );
    let body = json!({
        "model": "not-this-one",
        "messages": [
            {"role": "developer", "content": "Be brief."},
            {"role": "user", "content": [{"type": "text", "text": "Hi"}]},
        ],
        "chat_template_kwargs": {"enable_thinking": false},
        "enable_thinking": true,
    });
    // Keyless from this computer (S-3.2).
    let answer = setup.post(ROUTE, &body.to_string(), false);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let prompt = "system:Be brief.;user:Hi;";
    assert_eq!(
        answer.json().unwrap(),
        json!({"input_tokens": prompt.chars().count() + 1, "model": NAME})
    );
    let applied = setup.received("/apply-template");
    assert_eq!(
        applied[0].json().unwrap(),
        json!({
            "messages": [
                {"role": "system", "content": "Be brief."},
                {"role": "user", "content": [{"type": "text", "text": "Hi"}]},
            ],
            "chat_template_kwargs": {"enable_thinking": false},
        })
    );
    assert_eq!(
        setup.received("/tokenize")[0].json().unwrap(),
        json!({"content": prompt, "add_special": true})
    );
    // A lone assistant turn is tried once more with an empty user turn.
    let lone = json!({"messages": [{"role": "assistant", "content": "Yes"}]});
    let answer = setup.post(ROUTE, &lone.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["input_tokens"], 21);
    assert_eq!(setup.received("/apply-template").len(), 3);
    setup.finish();
}

#[test]
fn s4_5_s5_8_refusals_ask_nothing_of_the_model_server() {
    let control = Control::every_start(Start {
        count_error: Some(BackendError::new(500, "server_error", "template broke")),
        ..Start::default()
    });
    let setup = Setup::new(
        "s4_5_s5_8_refusals_ask_nothing_of_the_model_server",
        &control,
        &[NAME],
        "",
    );
    let picture = json!({"messages": [{"role": "user", "content": [{"type": "image_url"}]}]});
    let answer = setup.post(ROUTE, &picture.to_string(), true);
    assert_eq!(
        error(&answer),
        (
            400,
            "unsupported_content".to_owned(),
            "Cannot count tokens for messages containing images.".to_owned()
        )
    );
    let unknown = json!({"messages": [{"role": "user", "content": [{"type": "file"}]}]});
    let answer = setup.post(ROUTE, &unknown.to_string(), true);
    assert_eq!(error(&answer).1, "unsupported_parameter");
    let answer = setup.post(ROUTE, r#"{"messages": []}"#, true);
    assert_eq!(error(&answer).1, "empty_prompt");
    assert!(setup.received("/apply-template").is_empty());
    // A model server that cannot count.
    let hello = json!({"messages": [{"role": "user", "content": "Hi"}]});
    let answer = setup.post(ROUTE, &hello.to_string(), true);
    assert_eq!(
        error(&answer),
        (
            502,
            "token_count_failed".to_owned(),
            "Unable to count tokens with the loaded model tokenizer.".to_owned()
        )
    );
    setup.finish();
}
