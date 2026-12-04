//! The body a local model's server gets for a chat (S-5.13): built new from
//! a fixed list of fields; every other field of the request is left out
//! without an error. Inside each field passed on, keys keep the caller's
//! order (S-5.16).
//!
//! `messages` are tidied (S-5.21), `tools` and `response_format` made safe
//! (S-5.17 to S-5.19), `max_tokens` and `seed` filled as S-5.14 and S-5.15
//! say, and `continue_final_message` sent only as S-5.22 says. Not built
//! yet: `tool_choice` (section 7) and section 6's sampling fields (several
//! answers are [`super::several`]). With
//! `tools`, `parallel_tool_calls` is the caller's `true` or `false`, else
//! the model entry's own `parallel_tool_calls` when it sets one, else
//! `true` (D-116, D-141).

use serde_json::{Map, Value, json};

mod clean;
mod history;
mod optional;
mod schema;
mod words;

pub(crate) use clean::{cleaned, is_cleaned};

use super::{checks, thinking};
use crate::llama::template::Template;
use crate::llama::words::Words;

/// The fields passed as sent when present and not `null` (S-5.13).
const AS_SENT: [&str; 8] = [
    "stream",
    "temperature",
    "top_p",
    "top_k",
    "min_p",
    "presence_penalty",
    "frequency_penalty",
    "tool_choice",
];

/// The body for `request` to the model server started as `model`, whose
/// chat template is `template` (S-5.13, S-6.15) and whose entry's own
/// `parallel_tool_calls` is `own_parallel` (`None` when it sets none) and
/// that runs with `context` tokens of context (`None` when not known).
pub(crate) fn build(
    request: &Map<String, Value>,
    (model, own_parallel, context): (&str, Option<bool>, Option<u32>),
    template: Option<&Template>,
    words: &Words,
) -> Map<String, Value> {
    let given = |key: &str| request.get(key).filter(|value| !value.is_null());
    let mut body = Map::new();
    body.insert("model".to_owned(), Value::String(model.to_owned()));
    for key in AS_SENT {
        if let Some(value) = given(key) {
            body.insert(key.to_owned(), value.clone());
        }
    }
    if let Some(Value::Array(messages)) = given("messages") {
        let tidied = history::tidy(messages, !checks::tool_or_format(request));
        body.insert(
            "messages".to_owned(),
            Value::Array(words::messages(&tidied, words)),
        );
    }
    if let Some(tools) = given("tools") {
        let (tools, choice) = words::tools(tools, given("tool_choice"), words);
        body.insert("tools".to_owned(), safe_tools(&tools));
        if let Some(choice) = choice {
            body.insert("tool_choice".to_owned(), choice);
        }
    }
    if let Some(format) = reply_format(request, &body) {
        body.insert("response_format".to_owned(), format);
    }
    let length = given("max_completion_tokens")
        .or_else(|| given("max_tokens"))
        .cloned()
        .unwrap_or_else(|| Value::from(context.map_or(DEFAULT_LENGTH, u64::from)));
    body.insert("max_tokens".to_owned(), length);
    if let Some(seed) = given("seed") {
        body.insert("seed".to_owned(), seed.clone());
        if fixed_seed(seed) {
            body.insert("cache_prompt".to_owned(), Value::Bool(false));
        }
    }
    if history::prefill(request) {
        body.insert("continue_final_message".to_owned(), Value::Bool(true));
        body.insert("add_generation_prompt".to_owned(), Value::Bool(false));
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

/// The reply length when neither the request nor the model's context says
/// (S-5.14).
const DEFAULT_LENGTH: u64 = 32_768;

/// `tools` with each function's `parameters` (when an object) made safe
/// (S-5.17) and its nested optional keys accepting any order (S-5.18), on a
/// copy; the rest as sent.
fn safe_tools(tools: &Value) -> Value {
    let mut tools = tools.clone();
    if let Value::Array(list) = &mut tools {
        for tool in list {
            if let Some(parameters @ Value::Object(_)) = tool
                .get_mut("function")
                .and_then(|function| function.get_mut("parameters"))
            {
                schema::safe(parameters);
                optional::any_order(parameters);
            }
        }
    }
    tools
}

/// Whether `seed`, as a 32-bit number, is not "random" (4294967295, so -1
/// too): then the prompt cache must stay off (S-5.15).
fn fixed_seed(seed: &Value) -> bool {
    whole(seed).is_some_and(|whole| whole.rem_euclid(1 << 32) != 4_294_967_295)
}

/// The whole number `seed` holds, when it is one.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a whole float seed is far inside i128, and a huge one saturates"
)]
pub(super) fn whole(seed: &Value) -> Option<i128> {
    let Value::Number(number) = seed else {
        return None;
    };
    number
        .as_i64()
        .map(i128::from)
        .or_else(|| number.as_u64().map(i128::from))
        .or_else(|| {
            number
                .as_f64()
                .filter(|float| float.is_finite())
                .map(|float| float as i128)
        })
}

/// The `response_format` to send (S-5.19), or none: left out when callable
/// tools are in `body` and `tool_choice` is not `"none"` (unless it is
/// `{"type": "text"}`); a `json_schema` one without `json_schema` gets its
/// `schema` put under it; its schemas are made safe (S-5.17).
fn reply_format(request: &Map<String, Value>, body: &Map<String, Value>) -> Option<Value> {
    let format = request
        .get("response_format")
        .filter(|value| !value.is_null())?;
    let callable = matches!(body.get("tools"), Some(Value::Array(tools)) if !tools.is_empty())
        && request.get("tool_choice") != Some(&Value::String("none".to_owned()));
    if callable && *format != json!({"type": "text"}) {
        tracing::info!("Ignoring response_format: callable tools cannot run under a schema");
        return None;
    }
    let Value::Object(object) = format else {
        return Some(format.clone());
    };
    let mut object = object.clone();
    if let Some(schema) = object.get_mut("schema") {
        schema::safe(schema);
    }
    if let Some(schema) = object
        .get_mut("json_schema")
        .and_then(|inner| inner.get_mut("schema"))
    {
        schema::safe(schema);
    }
    let moves = object.get("type") == Some(&json!("json_schema"))
        && object.get("json_schema").is_none_or(Value::is_null)
        && object.contains_key("schema");
    if !moves {
        return Some(Value::Object(object));
    }
    let mut rebuilt = Map::new();
    for (key, value) in object {
        match key.as_str() {
            "schema" => {
                rebuilt.insert("json_schema".to_owned(), json!({"schema": value}));
            }
            "json_schema" => {}
            _ => {
                rebuilt.insert(key, value);
            }
        }
    }
    Some(Value::Object(rebuilt))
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

#[cfg(test)]
#[path = "body-fields-tests.rs"]
mod field_tests;
