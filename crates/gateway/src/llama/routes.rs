//! llama-server's own routes, which the Gateway refuses on purpose
//! (S-4.16): the llama.cpp area signs them up as refused paths. And
//! `GET /admin/llama/options` (S-11.14): the options the model server in
//! use accepts, read from its help (S-11.13), for an editor of extra
//! options; for this computer only (S-3.4), with the key or the sign-in
//! cookie (S-3.6). It never fails because of the model server: when its
//! help cannot be read, the answer says so with `probe_ok`.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;

use super::extra_args::managed::MANAGED;
use super::extra_args::{WINDOWS_COMMAND_BUDGET, max_bytes};
use super::help::{Help, default_parallel_slots};
use crate::auth::decode;
use crate::http::Gate;
use crate::http::error::{ApiError, json};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, schema};
use crate::http::registry::{Access, REFUSED_PATHS, ROUTES, Route, Scope, now};

/// llama-server's own routes, written as S-4.16 compares them (no `/` at
/// either end, lower case); `slots/{*rest}` is every path under `slots/`.
#[distributed_slice(REFUSED_PATHS)]
#[expect(
    unsafe_code,
    reason = "linkme puts the paths in the linker section the registry reads"
)]
static LLAMA_SERVER_PATHS: &[&str] = &[
    "apply-template",
    "audio/transcriptions",
    "chat/completions",
    "chat/completions/input_tokens",
    "completion",
    "completions",
    "cors-proxy",
    "detokenize",
    "embedding",
    "embeddings",
    "health",
    "infill",
    "lora-adapters",
    "metrics",
    "models",
    "models/load",
    "models/sse",
    "models/unload",
    "props",
    "rerank",
    "reranking",
    "responses",
    "responses/input_tokens",
    "slots",
    "slots/{*rest}",
    "tokenize",
    "tools",
    "v1/chat/completions/control",
    "v1/chat/completions/input_tokens",
    "v1/health",
    "v1/rerank",
    "v1/reranking",
    "v1/responses/input_tokens",
    "v1/stream",
    "v1/streams/lookup",
];

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static LLAMA_OPTIONS: Route = Route {
    method: "GET",
    pattern: "/admin/llama/options",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: llama_options,
    lists_problems: false,
    doc: Operation {
        id: "get_llama_options",
        description: "Lists the options the model server in use accepts, read from its `--help`, for an editor of a local model's `extra_args`: every option name (each alias apart) with its description, the names that take no value, and the options the Gateway manages, which `extra_args` may not hold. \
            Also the limits on `extra_args` (`max_bytes`, and on Windows the command-line budget) and the model server's own number of request slots when `parallel` is not set. \
            It never fails because of the model server: when its help cannot be read (no model server, a program that prints none, a time-out), `probe_ok` is false and `flags` and `switch_flags` are empty, so the options are unverified, not unknown. \
            The help is read once per program file. With `managed_only=true` the model server is not asked.",
        tag: Tag::Loading,
        marks: Marks::READ,
        path: &[],
        query: &[Parameter {
            name: "managed_only",
            description: "`true` to list only what does not need the model server (`flags` empty, `probe_ok` false). Also `1`/`0`, `yes`/`no`, `on`/`off`; default `false`.",
            required: false,
            schema: schema::<bool>,
            example: "true",
        }],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The options the model server accepts and the limits on extra options.",
            content: Content::Json {
                schema: schema::<Options>,
                example: include_str!("examples/get_llama_options.json"),
            },
        }],
    },
};

/// The answer of `GET /admin/llama/options` (S-11.14).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "LlamaOptions")]
pub(crate) struct Options {
    /// Every option name the help gives (each alias apart) with its
    /// description; empty when the help was not read.
    flags: BTreeMap<String, String>,
    /// The options a checked `extra_args` list may not hold, sorted.
    managed: Vec<&'static str>,
    /// The names in `flags` that take no value.
    switch_flags: Vec<String>,
    /// The most bytes of UTF-8 an `extra_args` list may hold: 24576 on
    /// Windows, else 32768.
    max_bytes: usize,
    /// The longest an `extra_args` list may be as one Windows command line,
    /// in characters after quoting: 24575 on Windows, else 0.
    windows_command_budget: usize,
    /// The model server's own number of request slots when `parallel` is
    /// not set: 4, or 1 when the help does not list `--kv-unified`.
    default_parallel_slots: u32,
    /// Whether `default_parallel_slots` is 1 because the help does not list
    /// `--kv-unified`.
    parallel_slots_clamped: bool,
    /// Whether the help was read.
    probe_ok: bool,
}

impl Options {
    /// The answer for the help `help` (S-11.14).
    pub(crate) fn of(help: &Help) -> Self {
        let mut managed = MANAGED.to_vec();
        managed.sort_unstable();
        let default_parallel_slots = default_parallel_slots(help);
        Self {
            flags: help.flags().clone(),
            managed,
            switch_flags: help.switch_flags().into_iter().map(str::to_owned).collect(),
            max_bytes: max_bytes(),
            windows_command_budget: if cfg!(windows) {
                WINDOWS_COMMAND_BUDGET
            } else {
                0
            },
            default_parallel_slots,
            parallel_slots_clamped: help.was_read() && default_parallel_slots == 1,
            probe_ok: help.was_read(),
        }
    }
}

/// The query's `managed_only` (S-11.14): exactly one of its words, `false`
/// when left out; else 400 `malformed_request`.
pub(crate) fn managed_only(query: &str) -> Result<bool, ApiError> {
    let given = query.split('&').find_map(|field| {
        let (name, value) = field.split_once('=').unwrap_or((field, ""));
        (decode(name).as_deref() == Some("managed_only")).then_some(value)
    });
    let Some(value) = given else {
        return Ok(false);
    };
    match decode(value).as_deref() {
        Some("true" | "1" | "yes" | "on") => Ok(true),
        Some("false" | "0" | "no" | "off") => Ok(false),
        _ => Err(ApiError::malformed(
            "managed_only: must be one of true, false, 1, 0, yes, no, on or off",
        )
        .with_param("managed_only")),
    }
}

/// `GET /admin/llama/options` (S-11.14).
fn llama_options(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let managed_only = match managed_only(parts.uri.query().unwrap_or_default()) {
        Ok(managed_only) => managed_only,
        Err(error) => return now(error.into_response()),
    };
    Box::pin(async move {
        let help = if managed_only {
            Arc::new(Help::unread())
        } else {
            gate.loads.help_now().await
        };
        let body = serde_json::to_vec(&Options::of(&help)).unwrap_or_default();
        json(StatusCode::OK, body)
    })
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
