//! The entries' keys: `[[dominion]]`, `[[endpoint]]`, `[[model]]`,
//! `[[local_model]]` (with its `speculative` and `multimodal_projector`
//! tables), `[[alias]]`, `[[stt_model]]` and `[[profile]]`.

use super::super::schema::Rule::{
    Bool, Custom, Load, Number, OneOf, Table, Text, TextList, TextTable, Whole,
};
use super::super::schema::{Check, Key};
use super::super::values;
use super::{MAX, NUMBER, SECRET_TEXT, WHOLE};

/// `[[dominion]]`: accepted with no effect (S-2.32).
pub(super) const DOMINION: &[Key] = &[
    Key::new("id", Text).unused(),
    Key::new("kind", Text).unused(),
    Key::new("max_concurrency", WHOLE).unused(),
    Key::new("max_queue", WHOLE).unused(),
    Key::new("policy", Text).unused(),
    Key::new("fair_scheduling", Bool).unused(),
    Key::new("vram_gb", NUMBER).unused(),
];

/// `[[endpoint]]` (S-16.1, S-16.x).
pub(super) const ENDPOINT: &[Key] = &[
    Key::new("id", Text),
    Key::new("protocol", OneOf(&["openai", "anthropic", "gemini"]))
        .said("{at}.protocol: one of openai, anthropic, gemini"),
    Key::new("base_url", Text),
    Key::new("api_key", Text).said(SECRET_TEXT),
    Key::new("headers", Custom(Check::new(values::headers))),
    Key::new("enabled", Bool),
    Key::new("dominion", Text).unused(),
];

/// The capability fields of an online model, in its entry or its
/// `[model.capabilities]` table (S-16.2).
const CAPABILITIES: &[Key] = &[
    Key::new("max_output", Whole(1, i64::MAX)),
    Key::new("default_temperature", NUMBER),
    Key::new("images", Bool),
    Key::new("parallel_tool_calls", Bool),
    Key::new("effort_levels", TextList),
    Key::new("default_effort", Text),
    Key::new("adaptive_thinking", Bool),
    Key::new("voices", TextList),
    Key::new("provider", Custom(Check::new(values::provider))),
];

/// `[[model]]` (S-16.2).
pub(super) const MODEL: &[Key] = &[
    Key::new("name", Text),
    Key::new(
        "kind",
        OneOf(&["chat", "embedding", "classifier", "speech"]),
    )
    .said("{at}.kind: one of chat, embedding, classifier, speech"),
    Key::new("description", Text),
    Key::new("context", Whole(1, i64::MAX)).said("{at}.context: a whole number from 1 up"),
    Key::new("thinking", OneOf(&["never", "always", "switchable"]))
        .said("{at}.thinking: one of never, always, switchable"),
    Key::new("upstream", Text),
    Key::new("endpoints", TextList),
    Key::new("max_output", Whole(1, i64::MAX)),
    Key::new("default_temperature", NUMBER),
    Key::new("images", Bool),
    Key::new("parallel_tool_calls", Bool),
    Key::new("effort_levels", TextList),
    Key::new("default_effort", Text),
    Key::new("adaptive_thinking", Bool),
    Key::new("voices", TextList),
    Key::new("provider", Custom(Check::new(values::provider))),
    Key::new("capabilities", Table(CAPABILITIES)),
    Key::new("default_max_tokens", WHOLE).unused(),
    Key::new("tool_dialect", Text).unused(),
    Key::new("dominion", Text).unused(),
];

/// `[local_model.speculative]` (S-15.14, S-15.30).
const SPECULATIVE: &[Key] = &[
    Key::new("type", Text).said("{at}: `{key}` must be a string"),
    Key::new("draft_max", Load(1, 16)),
    Key::new("source", Text),
    Key::new("sha256", Text),
];

/// `[local_model.multimodal_projector]` (S-14.34).
const PROJECTOR: &[Key] = &[Key::new("source", Text), Key::new("sha256", Text)];

/// A sampling default (S-6.9).
const fn sampling(name: &'static str, low: f64, high: f64, message: &'static str) -> Key {
    Key::new(name, Number(low, high)).said(message)
}

/// `[[local_model]]` (S-2.26, S-6, S-9.2, S-11.1, S-11.25, S-12, S-14,
/// S-15, S-22.14).
pub(super) const LOCAL_MODEL: &[Key] = &[
    Key::new("name", Text),
    Key::new("source", Text),
    Key::new("sha256", Text),
    Key::new("kind", OneOf(&["chat", "embedding", "classifier"]))
        .said("{at}.kind: one of chat, embedding, classifier"),
    Key::new("description", Text).said("{at}.description: a string"),
    Key::new("thinking", OneOf(&super::super::model::THINKING_VALUES))
        .said("{at}.thinking: one of never, always, switchable"),
    Key::new("max_output", Whole(1, i64::MAX))
        .said("{at}.max_output: a whole number from 1 up, and not above context"),
    Key::new("parallel_tool_calls", Bool).said("{at}.parallel_tool_calls: true or false"),
    Key::new("context", Load(1, 1_048_576)),
    Key::new("parallel", Load(1, 64)),
    Key::new("gpu_layers", Custom(Check::new(values::gpu_layers))),
    Key::new("flash_attention", Bool).said("{at}: `flash_attention` must be true or false"),
    Key::new("cache_type_k", Text).said("{at}: `{key}` must be a string"),
    Key::new("cache_type_v", Text).said("{at}: `{key}` must be a string"),
    Key::new("n_batch", Load(1, 65_536)),
    Key::new("n_ubatch", Load(1, 65_536)),
    Key::new("ctx_checkpoints", Load(0, 256)),
    Key::new("cache_ram", Load(-1, 1_048_576)),
    Key::new("memory_mapping", Custom(Check::new(values::memory_mapping))),
    Key::new("chat_template", Custom(Check::new(values::chat_template))),
    Key::new("chat_template_file", Text).said("{at}: `{key}` must be a string"),
    Key::new("n_predict", Load(-1, MAX)),
    Key::new("extra_args", TextList),
    Key::new("env", TextTable).said("{at}.env must be a table of text values"),
    Key::new(
        "reasoning_budget",
        Custom(Check::new(values::reasoning_budget)),
    ),
    Key::new(
        "reasoning_budget_message",
        Custom(Check::new(values::reasoning_budget_message)),
    ),
    Key::new("n_cpu_moe", Load(0, MAX)),
    Key::new("gpus", Custom(Check::new(values::gpus))),
    Key::new("tensor_split", Custom(Check::new(values::tensor_split))),
    Key::new("adapters", Custom(Check::new(values::adapters))),
    Key::new("speculative", Table(SPECULATIVE)),
    Key::new("images", Bool).said("{at}: `images` must be true or false"),
    Key::new("multimodal_projector", Table(PROJECTOR)),
    Key::new("engine", OneOf(&["llama-cpp", "sglang", "vllm", "npu"]))
        .said("{at}.engine: one of llama-cpp, sglang, vllm, npu"),
    sampling(
        "default_temperature",
        0.0,
        2.0,
        "{at}.{key}: a number from 0 to 2",
    ),
    sampling(
        "default_top_p",
        0.0,
        1.0,
        "{at}.{key}: a number from 0 to 1",
    ),
    Key::new("default_top_k", Whole(-1, 100)).said("{at}.{key}: a whole number from -1 to 100"),
    sampling(
        "default_min_p",
        0.0,
        1.0,
        "{at}.{key}: a number from 0 to 1",
    ),
    sampling(
        "default_presence_penalty",
        0.0,
        2.0,
        "{at}.{key}: a number from 0 to 2",
    ),
    sampling(
        "default_repetition_penalty",
        1.0,
        2.0,
        "{at}.{key}: a number from 1 to 2",
    ),
    Key::new("vram_gb", NUMBER).unused(),
    Key::new("dominion", Text).unused(),
    Key::new("effort_levels", TextList).unused(),
    Key::new("default_effort", Text).unused(),
    Key::new("adaptive_thinking", Bool).unused(),
    Key::new("voices", TextList).unused(),
    Key::new("provider", Text).unused(),
];

/// `[[alias]]` (S-9.12).
pub(super) const ALIAS: &[Key] = &[Key::new("name", Text), Key::new("model", Text)];

/// `[[stt_model]]` (S-23.3).
pub(super) const STT_MODEL: &[Key] = &[
    Key::new("name", Text),
    Key::new("role", OneOf(&["interim", "final"])).said("{at}.role must be interim or final"),
    Key::new("source", Custom(Check::new(values::speech_source))),
    Key::new("sha256", Custom(Check::new(values::sha256))),
    Key::new("vram_gb", NUMBER).unused(),
    Key::new("dominion", Text).unused(),
];

/// `[[profile]]` (C-7, S-2.5).
pub(super) const PROFILE: &[Key] = &[Key::new("name", Text), Key::new("models", TextList)];
