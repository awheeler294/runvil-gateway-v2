//! The sections' keys: `[server]`, `[timeouts]`, `[local]`, `[downloads]`,
//! `[hf]`, `[tools.web_search]`, `[stt]`, `[ui]` and `[workshop]`, each
//! with its meaning in the spec's words (decision 513).

use super::super::schema::Key;
use super::super::schema::Rule::{Bool, Custom, Number, OneOf, Table, Text, TextList, Whole};
use super::super::values;
use super::{SECRET_TEXT, at_least_one};

/// `[server]` (S-2.21, S-2.28, S-2.29, S-2.31; ENHANCEMENTS.md E-1, E-3).
pub(super) const SERVER: &[Key] = &[
    Key::new("bind", Text).means(
        "The address and port the Gateway listens on; port 0 takes any free port on this computer.",
    ),
    Key::new("api_key", Text).said(SECRET_TEXT).means(
        "The one key programs send to use the Gateway, a secret; never empty. With none in the file, the Gateway makes its own and saves it.",
    ),
    Key::new("trust_loopback", Bool)
        .means("Admit callers on this computer without the key, to the routes the owner allowed."),
    Key::new("request_monitor", Bool).means("Keep recent requests and replies in memory."),
    Key::new("lan_access", Bool).means(
        "Let phones and other computers at home use the models: the Gateway also listens on this computer's network addresses, on lan_port. Callers arriving this way always need the key.",
    ),
    Key::new("lan_port", Whole(1, 65_535))
        .said("server.lan_port must be a whole number from 1 to 65535")
        .means("The port other computers at home use while lan_access is on; the same at every start."),
    Key::new("max_request_mb", Whole(1, i64::MAX))
        .said("server.max_request_mb must be at least 1")
        .means("The largest request body accepted on every route, in MiB (1,048,576 bytes)."),
    Key::new("public_tunnel", Bool).means(
        "Give the Gateway a temporary public address through Cloudflare, so its models can be reached from anywhere.",
    ),
    Key::new("cors_origins", Custom(values::ORIGINS)).means(
        "Websites allowed to call the Gateway from a browser, as origins (scheme://host[:port], no path; \"*\" is not allowed). Such a site must send the key.",
    ),
    Key::new(
        "log_level",
        OneOf(&["error", "warn", "info", "debug", "trace"]),
    )
    .said("server.log_level must be error, warn, info, debug, or trace")
    .means("How much gateway.log records. When RUST_LOG is set, it decides instead."),
    Key::new("cloud_models_url", Custom(values::HTTPS_ADDRESS)).means(
        "The https:// address the cloud model sheet is downloaded from. When RUNVIL_MODELS_SHEET_URL is set, it decides instead.",
    ),
    Key::new("mcp_server", Bool).means(
        "Turns on the agent tools over the Model Context Protocol, for this computer only; off by default, and a change takes effect at apply. The agent tools are not in this build yet, so for now it changes nothing.",
    ),
];

/// `[timeouts]` (S-2.22).
pub(super) const TIMEOUTS: &[Key] = &[
    at_least_one("load_stall_seconds")
        .means("A model load fails after this many seconds without progress."),
    at_least_one("load_max_seconds").means("A model load fails after this many seconds in all."),
    Key::new("first_token_seconds", Whole(0, i64::MAX))
        .means("A reply must start within this many seconds; 0 means no limit."),
    at_least_one("stream_stall_seconds")
        .means("The longest gap, in seconds, once a reply has started."),
    at_least_one("keepalive_seconds")
        .means("How often, in seconds, a keep-alive is sent in a streamed reply."),
    Key::new("queue_wait_seconds", Whole(0, i64::MAX))
        .means("The longest wait, in seconds, in a model's waiting line; 0 means no limit."),
];

/// `[local]` (S-2.23).
pub(super) const LOCAL: &[Key] = &[
    Key::new("cache_dir", Text).means(
        "The cache root; the program's llama.cpp install is in its llama.cpp folder. Default: the .runvil folder in the home folder.",
    ),
    Key::new("model_storage_dir", Text).means(
        "Where downloaded models go; listings and Remove from disk use it too. Default: the models folder inside cache_dir.",
    ),
    Key::new("llama_server_path", Text).means(
        "An exact model server program, used instead of the program's own llama.cpp install. Default: none.",
    ),
    Key::new("llama_backend", OneOf(&["auto", "cuda-blackwell", "cuda", "vulkan"]))
        .said("local.llama_backend must be auto, cuda-blackwell, cuda, or vulkan")
        .unused()
        .means("The existing format's llama.cpp build choice; accepted and kept, with no effect."),
    Key::new("scan_dirs", Custom(values::SCAN_DIRS)).means(
        "Extra folders to look for models in: each a folder (its subfolders not searched) or a table { path, subfolders = true }. A folder appears once.",
    ),
    Key::new("max_loaded_models", Whole(0, i64::MAX))
        .said("local.max_loaded_models must be a whole number, 0 or more (0 = no limit)")
        .means("The most local models loaded at once; 0 means no limit."),
    Key::new("max_queue", Whole(1, i64::MAX))
        .said("local.max_queue must be at least 1 (leave it out for the default)")
        .means("The waiting-line limit per model. Left out: 16 per request slot, at least 64."),
    Key::new("idle_unload_seconds", Custom(values::IDLE_UNLOAD))
        .means("Unload a model after this many seconds unused: 0 (never) or at least 60."),
    Key::new("load_on_request", Bool).means("Load the model a request names."),
    Key::new("idle_unload_save_slots", Bool)
        .means("Save conversations when a model is unloaded for idleness."),
    Key::new("idle_unload_requested_only", Bool)
        .means("Unload for idleness only the models a request loaded."),
    Key::new("pin_in_memory", Bool)
        .means("Keep models in memory; they are never unloaded for idleness."),
    Key::new("reserve_ram", Bool).means(
        "Whether a model file may be locked into the computer's memory; false leaves that memory free for the computer.",
    ),
    Key::new("co_residency", OneOf(&["off", "fit", "always"]))
        .said("local.co_residency must be off, fit, or always")
        .means("Several models side by side: off, fit or always."),
    Key::new("vram_fraction", Number(0.1, 1.0))
        .said("local.vram_fraction must be from 0.1 to 1.0 (the share of a graphics card a model may use)")
        .means("The share of a graphics card a model load may use."),
    Key::new("stats_interval_seconds", Whole(0, i64::MAX))
        .said("local.stats_interval_seconds must be a whole number, 0 or more (0 = off)")
        .means("Speed statistics in the log every this many seconds; 0 means off."),
    Key::new("embedding_model", Custom(values::EMBEDDING_MODEL))
        .means("The model that answers embeddings by default. Left out: the built-in default."),
    Key::new("embedding_device", OneOf(&["auto", "cpu", "gpu"]))
        .said("local.embedding_device must be auto, cpu, or gpu")
        .means("Where the embedding model runs: auto, cpu or gpu."),
];

/// `[downloads]` (S-2.24).
pub(super) const DOWNLOADS: &[Key] = &[
    Key::new("hub", OneOf(&["huggingface", "modelscope"]))
        .said("downloads.hub must be huggingface or modelscope")
        .means("Where models are listed and downloaded from. Left out: chosen automatically."),
    Key::new("transport", OneOf(&["http", "xet", "auto"]))
        .said("Download transport must be one of: http, xet, auto.")
        .means("How files are fetched: http, xet or auto."),
    Key::new("speed_limit_mbps", Custom(values::SPEED_LIMIT)).means(
        "Download speed limit in Mbit/s (1 Mbit/s is 125,000 bytes a second); 0 means none. Running downloads keep their speed.",
    ),
    Key::new("on_request", Bool)
        .means("Download a model a request names (only with [local] load_on_request on)."),
];

/// `[hf]` (S-2.25).
pub(super) const HF: &[Key] = &[
    Key::new("base_url", Text).means("The Hugging Face address; a mirror may be named."),
    Key::new("cache_dir", Text).means(
        "The Hugging Face hub cache, read only. Default: from HF_HUB_CACHE or HF_HOME, else the .cache folder's huggingface hub folder in the home folder.",
    ),
    Key::new("token", Text).said(SECRET_TEXT).means(
        "The Hugging Face token, a secret. HF_TOKEN, when set, wins over a token saved from the Settings page. Default: none.",
    ),
];

/// `[tools.web_search]` (S-23.8).
pub(super) const WEB_SEARCH: &[Key] = &[
    Key::new("provider", OneOf(&["brave"]))
        .said("tools.web_search.provider must be brave")
        .means("The search provider: brave (Brave Search). Needed when the section is there."),
    Key::new("api_key", Text)
        .said(SECRET_TEXT)
        .means("The provider's key, a secret: text, or a ${VAR} reference. Default: none."),
    Key::new("base_url", Custom(values::WEB_ADDRESS)).means(
        "The provider's address: an https:// address, or a plain http:// one only on this computer.",
    ),
    Key::new("default_count", Custom(values::COUNT))
        .means("Results when a request gives no count; not above max_count."),
    Key::new("max_count", Custom(values::COUNT)).means("The most results a request can get."),
    Key::new("max_per_host", Custom(values::COUNT)).means("The most results from one site."),
    Key::new("default_freshness", Custom(values::FRESHNESS)).means(
        "Freshness when a request gives none: \"\" (none), pd, pw, pm, py or YYYY-MM-DDtoYYYY-MM-DD.",
    ),
    Key::new("default_safesearch", Custom(values::SAFESEARCH)).means(
        "Safe search when a request gives none: \"\" (the provider's own), off, moderate or strict.",
    ),
    Key::new("strip_tracking", Bool).means("Remove tracking parameters from result links."),
];

/// `[tools]`: only `[tools.web_search]`.
pub(super) const TOOLS: &[Key] = &[Key::new("web_search", Table(WEB_SEARCH))
    .means("The web search for programs. Without this table the search route answers 404.")];

/// `[stt]` (S-23.2).
pub(super) const STT: &[Key] = &[
    at_least_one("window_seconds")
        .means("Seconds of the latest audio transcribed in each pass."),
    at_least_one("interval_ms").means("Milliseconds between passes while a take records."),
    Key::new("vocabulary", TextList).means(
        "Words both passes are steered toward (names, terms). One longer than the speech model's prompt room is cut to fit.",
    ),
    Key::new("whisper_backend", OneOf(&["auto", "cpu", "cuda"]))
        .said("stt.whisper_backend must be auto, cpu, or cuda")
        .means("Which build of the speech runtime to use on Windows x86-64 and Linux x86-64."),
];

/// `[ui]` (S-2.30).
pub(super) const UI: &[Key] = &[Key::new("favorite_models", TextList)
    .said("ui.favorite_models must be a list of model names")
    .means(
        "Models shown first, marked as favourites and in this order, in the Settings page's model lists and pickers. A name that matches no model is kept and skipped.",
    )];

/// `[workshop]`: accepted with no effect (S-2.32).
pub(super) const WORKSHOP: &[Key] = &[
    Key::new("bind", Text)
        .unused()
        .means("The existing format's Workshop address; accepted and kept, with no effect."),
    Key::new("open_browser", Bool).unused().means(
        "The existing format's browser switch for Workshop; accepted and kept, with no effect.",
    ),
];
