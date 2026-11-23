//! Every section and key the settings file may hold: the spec's (S-2.21 to
//! S-2.31, and the sections each points to) and every key of the existing
//! format (S-2.32), each with what its value must be.

use super::schema::Rule::{
    Bool, Custom, Load, Number, OneOf, Table, Text, TextList, TextTable, Whole,
};
use super::schema::{Key, Rule, Shape};
use super::values;

/// The largest count the model server takes for many options.
const MAX: i64 = 2_147_483_647;

/// The kind problem of a secret, said without a `:` after its name, which
/// the log reads as a key to hide (S-3.15).
const SECRET_TEXT: &str = "{at}.{key} must be text";

/// Any whole number.
const WHOLE: Rule = Whole(i64::MIN, i64::MAX);

/// Any number.
const NUMBER: Rule = Number(f64::MIN, f64::MAX);

/// A whole number of at least 1, with S-2.4's message.
const fn at_least_one(name: &'static str) -> Key {
    Key::new(name, Whole(1, i64::MAX)).said("{at}.{key} must be at least 1")
}

/// `[server]` (S-2.21, S-2.28, S-2.29, S-2.31; ENHANCEMENTS.md E-1, E-3).
const SERVER: &[Key] = &[
    Key::new("bind", Text),
    Key::new("api_key", Text).said(SECRET_TEXT),
    Key::new("trust_loopback", Bool),
    Key::new("request_monitor", Bool),
    Key::new("lan_access", Bool),
    Key::new("lan_port", Whole(1, 65_535))
        .said("server.lan_port must be a whole number from 1 to 65535"),
    Key::new("max_request_mb", Whole(1, i64::MAX)).said("server.max_request_mb must be at least 1"),
    Key::new("public_tunnel", Bool),
    Key::new("cors_origins", Custom(values::origins)),
    Key::new(
        "log_level",
        OneOf(&["error", "warn", "info", "debug", "trace"]),
    )
    .said("server.log_level must be error, warn, info, debug, or trace"),
    Key::new("cloud_models_url", Custom(values::https_address)),
    Key::new("mcp_server", Bool),
];

/// `[timeouts]` (S-2.22).
const TIMEOUTS: &[Key] = &[
    at_least_one("load_stall_seconds"),
    at_least_one("load_max_seconds"),
    Key::new("first_token_seconds", Whole(0, i64::MAX)),
    at_least_one("stream_stall_seconds"),
    at_least_one("keepalive_seconds"),
    Key::new("queue_wait_seconds", Whole(0, i64::MAX)),
];

/// `[local]` (S-2.23).
const LOCAL: &[Key] = &[
    Key::new("cache_dir", Text),
    Key::new("model_storage_dir", Text),
    Key::new("llama_server_path", Text),
    Key::new("llama_backend", OneOf(&["auto", "cuda-blackwell", "cuda", "vulkan"]))
        .said("local.llama_backend must be auto, cuda-blackwell, cuda, or vulkan")
        .unused(),
    Key::new("scan_dirs", Custom(values::scan_dirs)),
    Key::new("max_loaded_models", Whole(0, i64::MAX))
        .said("local.max_loaded_models must be a whole number, 0 or more (0 = no limit)"),
    Key::new("max_queue", Whole(1, i64::MAX))
        .said("local.max_queue must be at least 1 (leave it out for the default)"),
    Key::new("idle_unload_seconds", Custom(values::idle_unload)),
    Key::new("load_on_request", Bool),
    Key::new("idle_unload_save_slots", Bool),
    Key::new("idle_unload_requested_only", Bool),
    Key::new("pin_in_memory", Bool),
    Key::new("reserve_ram", Bool),
    Key::new("co_residency", OneOf(&["off", "fit", "always"]))
        .said("local.co_residency must be off, fit, or always"),
    Key::new("vram_fraction", Number(0.1, 1.0))
        .said("local.vram_fraction must be from 0.1 to 1.0 (the share of a graphics card a model may use)"),
    Key::new("stats_interval_seconds", Whole(0, i64::MAX))
        .said("local.stats_interval_seconds must be a whole number, 0 or more (0 = off)"),
    Key::new("embedding_model", Text),
    Key::new("embedding_device", OneOf(&["auto", "cpu", "gpu"]))
        .said("local.embedding_device must be auto, cpu, or gpu"),
];

/// `[downloads]` (S-2.24).
const DOWNLOADS: &[Key] = &[
    Key::new("hub", OneOf(&["huggingface", "modelscope"]))
        .said("downloads.hub must be huggingface or modelscope"),
    Key::new("transport", OneOf(&["http", "xet", "auto"]))
        .said("Download transport must be one of: http, xet, auto."),
    Key::new("speed_limit_mbps", Custom(values::speed_limit)),
    Key::new("on_request", Bool),
];

/// `[hf]` (S-2.25).
const HF: &[Key] = &[
    Key::new("base_url", Text),
    Key::new("cache_dir", Text),
    Key::new("token", Text).said(SECRET_TEXT),
];

/// `[tools.web_search]` (S-23.8).
const WEB_SEARCH: &[Key] = &[
    Key::new("provider", OneOf(&["brave"])).said("tools.web_search.provider must be brave"),
    Key::new("api_key", Text).said(SECRET_TEXT),
    Key::new("base_url", Custom(values::web_address)),
    Key::new("default_count", Custom(values::count)),
    Key::new("max_count", Custom(values::count)),
    Key::new("max_per_host", Custom(values::count)),
    Key::new("default_freshness", Custom(values::freshness)),
    Key::new("default_safesearch", Custom(values::safesearch)),
    Key::new("strip_tracking", Bool),
];

/// `[tools]`: only `[tools.web_search]`.
const TOOLS: &[Key] = &[Key::new("web_search", Table(WEB_SEARCH))];

/// `[stt]` (S-23.2).
const STT: &[Key] = &[
    at_least_one("window_seconds"),
    at_least_one("interval_ms"),
    Key::new("vocabulary", TextList),
    Key::new("whisper_backend", OneOf(&["auto", "cpu", "cuda"]))
        .said("stt.whisper_backend must be auto, cpu, or cuda"),
];

/// `[ui]` (S-2.30).
const UI: &[Key] =
    &[Key::new("favorite_models", TextList)
        .said("ui.favorite_models must be a list of model names")];

/// `[workshop]`: accepted with no effect (S-2.32).
const WORKSHOP: &[Key] = &[
    Key::new("bind", Text).unused(),
    Key::new("open_browser", Bool).unused(),
];

/// `[[dominion]]`: accepted with no effect (S-2.32).
const DOMINION: &[Key] = &[
    Key::new("id", Text).unused(),
    Key::new("kind", Text).unused(),
    Key::new("max_concurrency", WHOLE).unused(),
    Key::new("max_queue", WHOLE).unused(),
    Key::new("policy", Text).unused(),
    Key::new("fair_scheduling", Bool).unused(),
    Key::new("vram_gb", NUMBER).unused(),
];

/// `[[endpoint]]` (S-16.1, S-16.x).
const ENDPOINT: &[Key] = &[
    Key::new("id", Text),
    Key::new("protocol", OneOf(&["openai", "anthropic", "gemini"]))
        .said("{at}.protocol: one of openai, anthropic, gemini"),
    Key::new("base_url", Text),
    Key::new("api_key", Text).said(SECRET_TEXT),
    Key::new("headers", Custom(values::headers)),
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
    Key::new("provider", Custom(values::provider)),
];

/// `[[model]]` (S-16.2).
const MODEL: &[Key] = &[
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
    Key::new("provider", Custom(values::provider)),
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
const LOCAL_MODEL: &[Key] = &[
    Key::new("name", Text),
    Key::new("source", Text),
    Key::new("sha256", Text),
    Key::new("kind", OneOf(&["chat", "embedding", "classifier"]))
        .said("{at}.kind: one of chat, embedding, classifier"),
    Key::new("description", Text).said("{at}.description: a string"),
    Key::new("thinking", OneOf(&super::model::THINKING_VALUES))
        .said("{at}.thinking: one of never, always, switchable"),
    Key::new("max_output", Whole(1, i64::MAX))
        .said("{at}.max_output: a whole number from 1 up, and not above context"),
    Key::new("parallel_tool_calls", Bool).said("{at}.parallel_tool_calls: true or false"),
    Key::new("context", Load(1, 1_048_576)),
    Key::new("parallel", Load(1, 64)),
    Key::new("gpu_layers", Custom(values::gpu_layers)),
    Key::new("flash_attention", Bool).said("{at}: `flash_attention` must be true or false"),
    Key::new("cache_type_k", Text).said("{at}: `{key}` must be a string"),
    Key::new("cache_type_v", Text).said("{at}: `{key}` must be a string"),
    Key::new("n_batch", Load(1, 65_536)),
    Key::new("n_ubatch", Load(1, 65_536)),
    Key::new("ctx_checkpoints", Load(0, 256)),
    Key::new("cache_ram", Load(-1, 1_048_576)),
    Key::new("memory_mapping", Custom(values::memory_mapping)),
    Key::new("chat_template", Custom(values::chat_template)),
    Key::new("chat_template_file", Text).said("{at}: `{key}` must be a string"),
    Key::new("n_predict", Load(-1, MAX)),
    Key::new("extra_args", TextList),
    Key::new("env", TextTable).said("{at}.env must be a table of text values"),
    Key::new("reasoning_budget", Custom(values::reasoning_budget)),
    Key::new(
        "reasoning_budget_message",
        Custom(values::reasoning_budget_message),
    ),
    Key::new("n_cpu_moe", Load(0, MAX)),
    Key::new("gpus", Custom(values::gpus)),
    Key::new("tensor_split", Custom(values::tensor_split)),
    Key::new("adapters", Custom(values::adapters)),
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
const ALIAS: &[Key] = &[Key::new("name", Text), Key::new("model", Text)];

/// `[[stt_model]]` (S-23.3).
const STT_MODEL: &[Key] = &[
    Key::new("name", Text),
    Key::new("role", OneOf(&["interim", "final"])).said("{at}.role must be interim or final"),
    Key::new("source", Custom(values::speech_source)),
    Key::new("sha256", Custom(values::sha256)),
    Key::new("vram_gb", NUMBER).unused(),
    Key::new("dominion", Text).unused(),
];

/// `[[profile]]` (C-7, S-2.5).
const PROFILE: &[Key] = &[Key::new("name", Text), Key::new("models", TextList)];

/// A list of entries with `keys`, each named by its key `label` and
/// needing the keys `required`.
const fn entries(
    keys: &'static [Key],
    label: &'static str,
    required: &'static [&'static str],
) -> Shape {
    Shape::Entries {
        keys,
        label,
        required,
    }
}

/// How the top-level name `name` is written, if the spec names it.
pub(super) fn shape(name: &str) -> Option<Shape> {
    Some(match name {
        "server" => Shape::Section(SERVER),
        "timeouts" => Shape::Section(TIMEOUTS),
        "local" => Shape::Section(LOCAL),
        "downloads" => Shape::Section(DOWNLOADS),
        "hf" => Shape::Section(HF),
        "tools" => Shape::Section(TOOLS),
        "stt" => Shape::Section(STT),
        "ui" => Shape::Section(UI),
        "workshop" => Shape::Section(WORKSHOP),
        "dominion" => entries(DOMINION, "id", &[]),
        "endpoint" => entries(ENDPOINT, "id", &[]),
        "model" => entries(MODEL, "name", &["name"]),
        "local_model" => entries(LOCAL_MODEL, "name", &["name", "source"]),
        "alias" => entries(ALIAS, "name", &["name", "model"]),
        "stt_model" => entries(STT_MODEL, "name", &["name", "role", "source"]),
        "profile" => entries(PROFILE, "name", &["name"]),
        _ => return None,
    })
}
