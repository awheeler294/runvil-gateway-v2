//! A load or unload route call's body (S-10.5, S-10.8): its `model`, its
//! flags, and the load settings a load gives (S-11.1's keys marked "yes"
//! that section 11 covers), each checked as S-11.2 says with every problem
//! listed in S-11.1's order, `gpu_layers` read loosely (S-11.7). The keys
//! of sections 12, 14, 15 and 22 are not read yet, so, like any other
//! field, they are ignored.
//!
//! The load route's load ([`Loads::load_calling`]) keeps what the call
//! gives for the model's later loads from the moment it begins, and puts
//! back what was kept before if it fails or is refused for any reason
//! (S-10.6).

use std::sync::Arc;

use axum::http::StatusCode;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Loaded, Loads};
use crate::hf::Whose;
use crate::http::error::{ApiError, ErrorType};
use crate::llama::models::Given;
use crate::settings::{GpuLayers, TEMPLATE_LIMIT, Written};

/// A load body (S-10.5), for the OpenAPI document only: [`parse`] and
/// [`settings`] read the body themselves, so their refusals keep the
/// spec's words.
#[derive(Deserialize, JsonSchema)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
#[schemars(description = "The model to load (S-10.5), and its load settings for this load.")]
pub(crate) struct LoadRequest {
    /// The model's name, as list_library gives it.
    pub(crate) model: String,
    /// Load it afresh even when it is loaded.
    #[serde(default)]
    pub(crate) reload: bool,
    /// Read and ignored by this version.
    #[serde(default)]
    pub(crate) keep_loaded: bool,
    /// Read and ignored by this version.
    #[serde(default)]
    pub(crate) allow_partial_fit: bool,
    /// Layers on the graphics card for this load, whatever the model's
    /// settings say: "auto", null or left out to let the Gateway fit them,
    /// -1 to leave them to llama.cpp, or a whole number from 0 to
    /// 2147483647 (text holding one is read too).
    #[serde(default)]
    pub(crate) gpu_layers: Option<Layers>,
    /// Memory format of the conversation memory's keys: f16, bf16, q8_0,
    /// q4_0, q4_1, q5_0, q5_1, iq4_nl or f32 (other text is not passed).
    #[serde(default)]
    pub(crate) cache_type_k: Option<String>,
    /// Memory format of the conversation memory's values, as cache_type_k.
    #[serde(default)]
    pub(crate) cache_type_v: Option<String>,
    /// Batch size, 1 to 65536.
    #[serde(default)]
    pub(crate) n_batch: Option<u32>,
    /// Micro-batch size, 1 to 65536.
    #[serde(default)]
    pub(crate) n_ubatch: Option<u32>,
    /// Conversation checkpoints, 0 (off) to 256.
    #[serde(default)]
    pub(crate) ctx_checkpoints: Option<u32>,
    /// Prompt cache size in MiB: -1 (no limit), 0 (off) or up to 1048576.
    #[serde(default)]
    pub(crate) cache_ram: Option<i64>,
    /// How the model file is held in memory: auto, none, mmap, mlock,
    /// mmap-mlock or direct-io.
    #[serde(default)]
    pub(crate) memory_mapping: Option<String>,
    /// A chat template as text, at most 524,288 bytes, used in place of
    /// the model's own; blank means not set.
    #[serde(default)]
    pub(crate) chat_template: Option<String>,
}

/// `gpu_layers` on the load route, for the OpenAPI document only.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
pub(crate) enum Layers {
    /// A whole number from -1 to 2147483647.
    Number(i64),
    /// "auto", or text holding a whole number.
    Text(String),
}

/// An unload body (S-10.8), for the OpenAPI document only, as
/// [`LoadRequest`].
#[derive(Deserialize, JsonSchema)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
#[schemars(description = "The model to unload (S-10.8).")]
pub(crate) struct UnloadRequest {
    /// The model's name.
    pub(crate) model: String,
    /// Unload it even while chats are using it.
    #[serde(default)]
    pub(crate) force: bool,
}

/// A load or unload body (S-10.5, S-10.8): its `model`, and each of
/// `flags` (`true` or `false`, `false` when left out). Other fields are
/// ignored.
pub(crate) fn parse(bytes: &[u8], flags: &[&str]) -> Result<(String, Vec<bool>), ApiError> {
    read(bytes, flags).map(|(model, flags, _)| (model, flags))
}

/// A body's model, flags and object.
type Body = (String, Vec<bool>, Map<String, Value>);

/// [`parse`], with the body's object.
pub(crate) fn read(bytes: &[u8], flags: &[&str]) -> Result<Body, ApiError> {
    let expected =
        |detail: &str| ApiError::malformed(format!("expected {{\"model\": \"<name>\"}}: {detail}"));
    let value: Value =
        serde_json::from_slice(bytes).map_err(|error| expected(&error.to_string()))?;
    let Value::Object(object) = value else {
        return Err(expected("the body is not a JSON object"));
    };
    let model = match object.get("model") {
        Some(Value::String(model)) => model.clone(),
        Some(_) => return Err(expected("`model` is not a string")),
        None => return Err(expected("`model` is missing")),
    };
    let mut values = Vec::with_capacity(flags.len());
    for flag in flags {
        match object.get(*flag) {
            None => values.push(false),
            Some(Value::Bool(value)) => values.push(*value),
            Some(_) => {
                return Err(ApiError::malformed(format!(
                    "`{flag}` must be true or false"
                )));
            }
        }
    }
    Ok((model, values, object))
}

/// The load settings a load route call gives, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Call {
    /// The layers it decides (S-11.7).
    pub(crate) layers: GpuLayers,
    /// The other settings it sets; `None` when it sets none.
    pub(crate) given: Option<Given>,
    /// S-11.2's problems, in S-11.1's order.
    pub(crate) problems: Vec<String>,
}

impl Call {
    /// The layers and settings, once the template given has been checked
    /// by S-11.20 on a blocking task (S-11.21); else 400
    /// `invalid_load_settings` with every problem, joined by `; `.
    async fn checked(self) -> Result<(GpuLayers, Option<Given>), ApiError> {
        let mut problems = self.problems;
        let template = self
            .given
            .as_ref()
            .and_then(|given| match &given.chat_template {
                Some(Written::Text(text)) => Some(text.clone()),
                _ => None,
            });
        if let Some(template) = template {
            let checked =
                tokio::task::spawn_blocking(move || crate::llama::template_check::check(&template))
                    .await
                    .unwrap_or_else(|error| {
                        Err(format!("the template could not be checked ({error})"))
                    });
            if let Err(problem) = checked {
                problems.push(format!("Chat template can't be used: {problem}"));
            }
        }
        if problems.is_empty() {
            Ok((self.layers, self.given))
        } else {
            Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                ErrorType::InvalidRequest,
                "invalid_load_settings",
                problems.join("; "),
            ))
        }
    }
}

/// The text `gpu_layers` must be on the load route (S-11.7).
const LAYERS: &str = "`gpu_layers` must be \"auto\" or a whole number from -1 to 2147483647";

/// `memory_mapping`'s values (S-11.2).
const MAPPINGS: [&str; 6] = ["auto", "none", "mmap", "mlock", "mmap-mlock", "direct-io"];

/// The load settings `object`, a load body, gives. A setting that is
/// `null` is not given, nor is a blank `chat_template` (S-11.18).
pub(crate) fn settings(object: &Map<String, Value>) -> Call {
    let mut problems = Vec::new();
    let field = |key: &str| object.get(key).filter(|value| !value.is_null());
    let layers = layers(field("gpu_layers")).unwrap_or_else(|problem| {
        problems.push(problem);
        GpuLayers::Auto
    });
    let mut text = |key: &str| match field(key) {
        None => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => {
            problems.push(format!("`{key}` must be a string"));
            None
        }
    };
    let cache_type_k = text("cache_type_k");
    let cache_type_v = text("cache_type_v");
    let mut whole = |key: &str, low: i64, high: i64| match field(key) {
        None => None,
        Some(Value::Bool(_)) => {
            problems.push(format!("`{key}`: Expected a number, got a boolean."));
            None
        }
        Some(value) => {
            let number = value
                .as_i64()
                .filter(|number| (low..=high).contains(number));
            if number.is_none() {
                problems.push(format!(
                    "`{key}` must be a whole number from {low} to {high}"
                ));
            }
            number
        }
    };
    let count = |number: Option<i64>| number.and_then(|number| u32::try_from(number).ok());
    let batch = count(whole("n_batch", 1, 65_536));
    let micro_batch = count(whole("n_ubatch", 1, 65_536));
    let ctx_checkpoints = count(whole("ctx_checkpoints", 0, 256));
    let cache_ram = whole("cache_ram", -1, 1_048_576);
    let memory_mapping = match field("memory_mapping") {
        Some(Value::String(text))
            if MAPPINGS.contains(&text.trim().to_ascii_lowercase().as_str()) =>
        {
            Some(text.clone())
        }
        None => None,
        Some(_) => {
            problems.push(
                "`memory_mapping` must be one of auto, none, mmap, mlock, mmap-mlock, direct-io"
                    .to_owned(),
            );
            None
        }
    };
    let chat_template = match field("chat_template") {
        None => None,
        Some(Value::String(text)) if text.len() > TEMPLATE_LIMIT => {
            problems.push("Chat template exceeds the 524288-byte limit.".to_owned());
            None
        }
        Some(Value::String(text)) => (!text.trim().is_empty()).then(|| text.clone()),
        Some(_) => {
            problems.push("`chat_template` must be a string".to_owned());
            None
        }
    };
    let given = Given {
        cache_type_k: cache_type_k.map(Written::Text),
        cache_type_v: cache_type_v.map(Written::Text),
        n_batch: batch,
        n_ubatch: micro_batch,
        ctx_checkpoints,
        cache_ram,
        memory_mapping: memory_mapping.map(Written::Text),
        chat_template: chat_template.map(Written::Text),
    };
    Call {
        layers,
        given: (given != Given::default()).then_some(given),
        problems,
    }
}

/// `gpu_layers` as the load route reads it (S-11.7, S-10.29): left out,
/// `null` or `"auto"` is fitting; else a whole number read loosely
/// ([`loose`]) from -1 to 2147483647.
fn layers(value: Option<&Value>) -> Result<GpuLayers, String> {
    let number = match value {
        None => return Ok(GpuLayers::Auto),
        Some(Value::String(text)) if text == "auto" => return Ok(GpuLayers::Auto),
        Some(Value::Bool(_)) => {
            return Err("`gpu_layers`: Expected a number, got a boolean.".to_owned());
        }
        Some(Value::Number(number)) => number.as_i64().or_else(|| {
            number
                .as_f64()
                .filter(|number| number.fract() == 0.0 && number.abs() < 9.2e18)
                .map(|number| {
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "a whole number well inside 64 bits"
                    )]
                    let whole = number as i64;
                    whole
                })
        }),
        Some(Value::String(text)) => loose(text),
        Some(_) => None,
    };
    match number {
        Some(-1) => Ok(GpuLayers::LlamaCpp),
        Some(number) => u32::try_from(number)
            .ok()
            .filter(|layers| *layers <= 2_147_483_647)
            .map(GpuLayers::Layers)
            .ok_or_else(|| LAYERS.to_owned()),
        None => Err(LAYERS.to_owned()),
    }
}

/// Text holding a whole number, as S-11.7 reads it: spaces around it, a
/// leading `+` or `-`, `_` only between digits, and a `.` followed
/// only by zeros; `None` for anything else or beyond 64 bits.
fn loose(text: &str) -> Option<i64> {
    let text = text.trim();
    let (negative, text) = match text.as_bytes().first() {
        Some(b'-') => (true, text.get(1..)?),
        Some(b'+') => (false, text.get(1..)?),
        _ => (false, text),
    };
    let (digits, fraction) = text.split_once('.').unwrap_or((text, ""));
    if !fraction.bytes().all(|byte| byte == b'0') {
        return None;
    }
    let bytes = digits.as_bytes();
    let between = |at: usize| {
        at > 0
            && bytes.get(at - 1).is_some_and(u8::is_ascii_digit)
            && bytes.get(at + 1).is_some_and(u8::is_ascii_digit)
    };
    let well_formed = !bytes.is_empty()
        && bytes
            .iter()
            .enumerate()
            .all(|(at, byte)| byte.is_ascii_digit() || (*byte == b'_' && between(at)));
    if !well_formed {
        return None;
    }
    let plain: String = digits.chars().filter(|c| *c != '_').collect();
    let signed = if negative { format!("-{plain}") } else { plain };
    signed.parse().ok()
}

impl Loads {
    /// The load route's load (S-10.5) of the model `given` names, with
    /// `call`'s settings: in S-10.5's order, the model is found, then the
    /// settings are checked (400 `invalid_load_settings`, S-11.2, with a
    /// template that cannot be used among the problems, S-11.21), before
    /// anything is stopped, loaded or remembered. Then they are kept for
    /// the model's later loads (S-10.6) and it is loaded with them, on a
    /// task of its own, so a call whose caller goes away still ends and is
    /// dropped if it fails. Calls for one model load in the order they
    /// began. `keep_loaded` is S-10.12's ask.
    pub(crate) async fn load_calling(
        self: &Arc<Self>,
        given: &str,
        (reload, whose): (bool, Whose),
        (call, keep_loaded): (Call, bool),
    ) -> Result<Loaded, ApiError> {
        let name = self.find(Some(given)).await?.name;
        let (layers, kept) = call.checked().await?;
        let models = &self.loader.models;
        let ticket = models.called(&name, layers, kept);
        let loads = Arc::clone(self);
        let owned = given.to_owned();
        let loading = tokio::spawn(async move {
            let models = &loads.loader.models;
            // An earlier call for this model ends first, so this one loads
            // with what it leaves behind (S-10.4, S-10.6).
            // An unload ends it while it waits.
            let mut changes = models.changes();
            loop {
                changes.borrow_and_update();
                if models.call_cancelled(&name, ticket.number()) {
                    ticket.end(false);
                    return Err(super::load_cancelled(&name));
                }
                if !models.earlier_call(&name, ticket.number()) || changes.changed().await.is_err()
                {
                    break;
                }
            }
            let loaded = loads
                .load_as(
                    &owned,
                    (reload, whose),
                    (Some(ticket.number()), keep_loaded),
                    &|| {},
                )
                .await;
            ticket.end(loaded.is_ok());
            loaded
        });
        loading.await.unwrap_or_else(|error| {
            Err(super::load_failed(format!(
                "model \"{given}\": its load ended ({error})"
            )))
        })
    }
}

#[cfg(test)]
#[path = "body-tests.rs"]
mod tests;
