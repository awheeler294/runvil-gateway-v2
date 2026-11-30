//! An OpenAI-style chat translated to Google's Gemini format and back
//! (S-16.18 to S-16.20, S-16.22): the request ([`request`], [`address`]),
//! the plain reply ([`reply`]) and the stream ([`stream`]).
//!
//! The request (S-16.18): `system` and `developer` turns are joined into
//! `systemInstruction`; assistant turns become `model` entries with their
//! text and their tool calls as `functionCall` parts; `tool` turns become
//! `functionResponse` parts in a user entry, named by the earlier call;
//! other turns are user entries. Text and `data:` pictures become parts,
//! other parts are dropped, and an empty text is left out (question 2's
//! recommendation). Entries left without parts are skipped, and
//! neighbours of the same role are merged. `temperature`, `top_p`, the
//! reply length and `stop` go into `generationConfig`; `tools` and
//! `tool_choice` are carried over in Gemini's terms with the schema
//! cleaned; every other field (`model` and `stream` included) is left out.

pub(super) mod reply;
pub(super) mod stream;

use std::collections::HashMap;
use std::fmt::Write as _;

use reqwest::Url;
use serde_json::{Map, Value, json};

use super::shapes::{given, texts};

/// The schema keys Gemini refuses, removed at every depth (S-16.18).
const REFUSED_KEYS: [&str; 5] = ["$schema", "additionalProperties", "$id", "$defs", "strict"];

/// The address for the model `upstream` at `base_url` (S-16.18), streamed
/// when `stream`. What an address can't carry in its path is
/// percent-encoded, `/` kept, so the name never changes the query
/// (decision G1). `None` when the name would lead outside
/// `<base_url>/models/`: a dot segment, its dots plain or written `%2e`
/// and its separator `/`, `\` or `%5c` (the conductor's ruling), or an
/// address whose path, once read, leaves it.
pub(super) fn address(base_url: &str, upstream: &str, stream: bool) -> Option<String> {
    let read = upstream
        .to_ascii_lowercase()
        .replace("%2e", ".")
        .replace("%5c", "/")
        .replace('\\', "/");
    if read
        .split('/')
        .any(|segment| segment == "." || segment == "..")
    {
        return None;
    }
    let mut name = String::new();
    for byte in upstream.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            name.push(char::from(byte));
        } else {
            let _ = write!(name, "%{byte:02X}");
        }
    }
    let method = if stream {
        "streamGenerateContent?alt=sse"
    } else {
        "generateContent"
    };
    let address = format!("{base_url}/models/{name}:{method}");
    let base = Url::parse(base_url).ok()?;
    let place = format!("{}/models/", base.path().trim_end_matches('/'));
    let path = Url::parse(&address).ok()?.path().to_owned();
    path.starts_with(&place).then_some(address)
}

/// The request's body for Gemini (S-16.18).
pub(super) fn request(chat: &Map<String, Value>) -> Map<String, Value> {
    let (system, contents) = contents(chat.get("messages"));
    let mut body = Map::new();
    if let Some(system) = system {
        body.insert(
            "systemInstruction".to_owned(),
            json!({"parts": [{"text": system}]}),
        );
    }
    body.insert("contents".to_owned(), Value::Array(contents));
    let mut config = Map::new();
    for (field, name) in [("temperature", "temperature"), ("top_p", "topP")] {
        if let Some(value) = given(chat, field) {
            config.insert(name.to_owned(), value.clone());
        }
    }
    if let Some(length) = given(chat, "max_completion_tokens").or_else(|| given(chat, "max_tokens"))
    {
        config.insert("maxOutputTokens".to_owned(), length.clone());
    }
    match chat.get("stop") {
        Some(Value::String(stop)) => {
            config.insert("stopSequences".to_owned(), json!([stop]));
        }
        Some(Value::Array(stops)) => {
            config.insert("stopSequences".to_owned(), Value::Array(stops.clone()));
        }
        _ => {}
    }
    if !config.is_empty() {
        body.insert("generationConfig".to_owned(), Value::Object(config));
    }
    let declarations: Vec<Value> = chat
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(declaration)
        .collect();
    // With no function tools, neither `tools` nor `toolConfig` is sent
    // (the conductor's ruling).
    if declarations.is_empty() {
        return body;
    }
    body.insert(
        "tools".to_owned(),
        json!([{"functionDeclarations": declarations}]),
    );
    if let Some(mode) = chat.get("tool_choice").and_then(tool_config) {
        body.insert(
            "toolConfig".to_owned(),
            json!({"functionCallingConfig": mode}),
        );
    }
    body
}

/// The system text and the contents, skipped and merged (S-16.18).
fn contents(turns: Option<&Value>) -> (Option<String>, Vec<Value>) {
    let mut system: Vec<String> = Vec::new();
    let mut out: Vec<(&'static str, Vec<Value>)> = Vec::new();
    // Each tool call's name, by its id, for the tool turns after it.
    let mut names: HashMap<&str, &Value> = HashMap::new();
    for turn in turns.and_then(Value::as_array).into_iter().flatten() {
        let content = turn.get("content");
        let (role, parts) = match turn.get("role").and_then(Value::as_str) {
            Some("system" | "developer") => {
                system.push(texts(content));
                continue;
            }
            Some("assistant") => ("model", assistant(turn, &mut names)),
            Some("tool") => {
                let id = turn.get("tool_call_id").and_then(Value::as_str);
                let name = id.and_then(|id| names.get(id).copied());
                let response = json!({
                    "name": name.cloned().unwrap_or_else(|| json!("")),
                    "response": {"content": texts(content)},
                });
                ("user", vec![json!({"functionResponse": response})])
            }
            _ => ("user", parts(content)),
        };
        if parts.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some((last, held)) if *last == role => held.extend(parts),
            _ => out.push((role, parts)),
        }
    }
    let contents = out
        .into_iter()
        .map(|(role, parts)| json!({"role": role, "parts": parts}))
        .collect();
    ((!system.is_empty()).then(|| system.join("\n\n")), contents)
}

/// A content's parts: a string as one text part (an empty one left out),
/// list parts as [`part`] says.
fn parts(content: Option<&Value>) -> Vec<Value> {
    match content {
        Some(Value::String(text)) if !text.is_empty() => vec![json!({"text": text})],
        Some(Value::Array(parts)) => parts.iter().filter_map(part).collect(),
        _ => Vec::new(),
    }
}

/// An assistant turn's parts: its content, then each tool call as
/// `functionCall`, its name kept in `names` by its id.
fn assistant<'a>(turn: &'a Value, names: &mut HashMap<&'a str, &'a Value>) -> Vec<Value> {
    let mut out = parts(turn.get("content"));
    for call in turn
        .get("tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let function = call.get("function");
        let field = |name: &str| function.and_then(|f| f.get(name));
        let name = field("name").unwrap_or(&Value::Null);
        if let Some(id) = call.get("id").and_then(Value::as_str) {
            names.insert(id, name);
        }
        let args = field("arguments")
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .unwrap_or_else(|| json!({}));
        out.push(json!({"functionCall": {"name": name, "args": args}}));
    }
    out
}

/// A content part in Gemini's terms: text, and pictures given as
/// `data:<type>;base64,<data>` in `image_url.url`; other parts dropped.
fn part(part: &Value) -> Option<Value> {
    match part.get("type").and_then(Value::as_str)? {
        "text" => Some(json!({"text": part.get("text").cloned()?})),
        "image_url" => {
            let url = part.get("image_url")?.get("url")?.as_str()?;
            let (mime_type, data) = url.strip_prefix("data:")?.split_once(";base64,")?;
            Some(json!({"inline_data": {"mime_type": mime_type, "data": data}}))
        }
        _ => None,
    }
}

/// A `function` tool as a function declaration; `None` for other kinds.
fn declaration(tool: &Value) -> Option<Value> {
    if tool.get("type").and_then(Value::as_str) != Some("function") {
        return None;
    }
    let function = tool.get("function");
    let field = |name: &str| function.and_then(|f| f.get(name));
    let mut out = json!({
        "name": field("name").cloned().unwrap_or(Value::Null),
        "description": field("description").and_then(Value::as_str).unwrap_or_default(),
    });
    if let Some(parameters) = field("parameters").filter(|p| p.is_object()) {
        out["parameters"] = cleaned(parameters);
    }
    Some(out)
}

/// `schema` without the keys Gemini refuses, at every depth and inside
/// lists (S-16.18).
fn cleaned(schema: &Value) -> Value {
    match schema {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, _)| !REFUSED_KEYS.contains(&key.as_str()))
                .map(|(key, value)| (key.clone(), cleaned(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(cleaned).collect()),
        other => other.clone(),
    }
}

/// `tool_choice` as `functionCallingConfig`; `None` for `"auto"` and any
/// other value.
fn tool_config(choice: &Value) -> Option<Value> {
    match choice {
        Value::String(choice) => match choice.as_str() {
            "none" => Some(json!({"mode": "NONE"})),
            "required" => Some(json!({"mode": "ANY"})),
            _ => None,
        },
        Value::Object(choice) if choice.get("type") == Some(&json!("function")) => {
            let name = choice.get("function")?.get("name")?;
            Some(json!({"mode": "ANY", "allowedFunctionNames": [name]}))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "gemini-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "gemini-fields-tests.rs"]
mod fields_tests;
