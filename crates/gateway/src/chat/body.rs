//! The body a local model's server gets for a chat (S-5.13): built new from
//! a fixed list of fields; every other field of the request is left out
//! without an error. Inside each field passed on, keys keep the caller's
//! order (S-5.16).
//!
//! The clean-ups the list refers to are not built yet and the fields go
//! as sent: `messages` (S-5.21 to S-5.24), `tools` and `tool_choice`
//! (S-5.17, S-5.18, S-5.25, section 7), `response_format` (S-5.19),
//! `max_tokens` (S-5.14: `max_tokens` as sent, `max_completion_tokens`
//! left out) and `seed` (S-5.15: no `cache_prompt`). `continue_final_message`
//! and `add_generation_prompt` are sent only as S-5.22 says, which is not
//! built, so never; section 6's sampling fields are not added. With
//! `tools`, `parallel_tool_calls` is the caller's `true` or `false`, else
//! the model entry's own `parallel_tool_calls` when it sets one, else
//! `true` (D-116, D-141).

use serde_json::{Map, Value};

use super::thinking;
use crate::llama::template::Template;

/// The fields passed as sent when present and not `null` (S-5.13).
const AS_SENT: [&str; 13] = [
    "messages",
    "stream",
    "temperature",
    "top_p",
    "top_k",
    "min_p",
    "presence_penalty",
    "frequency_penalty",
    "tools",
    "tool_choice",
    "response_format",
    "max_tokens",
    "seed",
];

/// The body for `request` to the model server started as `model`, whose
/// chat template is `template` (S-5.13, S-6.15) and whose entry's own
/// `parallel_tool_calls` is `own_parallel` (`None` when it sets none).
pub(crate) fn build(
    request: &Map<String, Value>,
    (model, own_parallel): (&str, Option<bool>),
    template: Option<&Template>,
) -> Map<String, Value> {
    let given = |key: &str| request.get(key).filter(|value| !value.is_null());
    let mut body = Map::new();
    body.insert("model".to_owned(), Value::String(model.to_owned()));
    for key in AS_SENT {
        if let Some(value) = given(key) {
            body.insert(key.to_owned(), value.clone());
        }
    }
    if request.get("stream") == Some(&Value::Bool(true))
        && let Some(options) = given("stream_options")
    {
        body.insert("stream_options".to_owned(), options.clone());
    }
    // Several tool calls in one reply unless the caller, else the model's
    // entry, says otherwise (the owner's decision, DECISIONS.md D-116;
    // the entry's key, D-141), only when `tools` are sent.
    if body.contains_key("tools") {
        let parallel = match request.get("parallel_tool_calls") {
            Some(Value::Bool(parallel)) => *parallel,
            _ => own_parallel.unwrap_or(true),
        };
        body.insert("parallel_tool_calls".to_owned(), Value::Bool(parallel));
    }
    if let Some(stop) = given("stop").and_then(stop) {
        body.insert("stop".to_owned(), stop);
    }
    if let Some(penalty) = given("repetition_penalty").or_else(|| given("repeat_penalty")) {
        body.insert("repeat_penalty".to_owned(), penalty.clone());
    }
    if let Some(bias) = given("logit_bias").filter(|bias| !is_empty(bias)) {
        body.insert("logit_bias".to_owned(), bias.clone());
    }
    if let Some(kwargs) = thinking::kwargs(request, template) {
        body.insert("chat_template_kwargs".to_owned(), kwargs);
    }
    body
}

/// `stop` as sent: a string becomes a one-item list; a list keeps only its
/// non-empty strings; nothing left, or another kind of value, sends none.
fn stop(value: &Value) -> Option<Value> {
    let kept: Vec<Value> = match value {
        Value::String(text) => vec![Value::String(text.clone())],
        Value::Array(items) => items
            .iter()
            .filter(|item| item.as_str().is_some_and(|text| !text.is_empty()))
            .cloned()
            .collect(),
        _ => Vec::new(),
    };
    (!kept.is_empty()).then_some(Value::Array(kept))
}

/// Whether `value` is an empty object or list.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Object(object) => object.is_empty(),
        Value::Array(items) => items.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
#[path = "body-tests.rs"]
mod tests;
