//! A local model's keys: `[[local_model]]` (S-2.26, S-6, S-9.2, S-11.1,
//! S-11.25, S-12, S-14, S-15, S-22.14), with its `speculative` and
//! `multimodal_projector` tables, each with its meaning in the spec's
//! words (decision 513) and, where the spec gives one, the fixed value a
//! key left out takes (decision 514).

use super::super::schema::Key;
use super::super::schema::Rule::{
    Bool, Custom, Load, Number, OneOf, Table, Text, TextList, TextTable, Whole,
};
use super::super::values;
use super::{MAX, NUMBER, kept};

/// `[local_model.speculative]` (S-15.14, S-15.21, S-15.30).
const SPECULATIVE: &[Key] = &[
    Key::new("type", Text)
        .said("{at}: `{key}` must be a string")
        .defaults_to("\"auto\"")
        .means(
            "How the model server drafts tokens ahead: auto, off, mtp, dspark, dflash, eagle3, ngram, mtp-ngram or ngram-simple; the existing format's draft-mtp is read as mtp.",
        ),
    Key::new("draft_max", Load(1, 16)).means(
        "Tokens a helper drafts per step, 1 to 16. Left out: 2 with a graphics card, 3 without (3 for DSpark).",
    ),
    Key::new("source", Text).means(
        "The helper file, used in place of the one the Gateway would find: a path on this computer, or an https link with its sha256 pin.",
    ),
    Key::new("sha256", Text).means("The helper file's SHA-256 pin: 64 hexadecimal digits."),
];

/// `[local_model.multimodal_projector]` (S-14.34, S-18.37).
const PROJECTOR: &[Key] = &[
    Key::new("source", Text).means(
        "The projector: a GGUF file on this computer, \"auto\" (the projector of the model's Hugging Face repo, for an org/repo:QUANT source), or an https link with its sha256 pin.",
    ),
    Key::new("sha256", Text).means("The projector file's SHA-256 pin: 64 hexadecimal digits."),
];

/// A sampling default (S-6.9), with its words.
const fn sampling(
    name: &'static str,
    (low, high): (f64, f64),
    message: &'static str,
    meaning: &'static str,
) -> Key {
    Key::new(name, Number(low, high))
        .said(message)
        .means(meaning)
}

/// A load setting the model server decides when it is left out (S-11.1).
const fn load(name: &'static str, low: i64, high: i64, meaning: &'static str) -> Key {
    Key::new(name, Load(low, high)).means(meaning)
}

/// `[[local_model]]`.
pub(super) const LOCAL_MODEL: &[Key] = &[
    Key::new("name", Text).means("The model's name in requests and lists; used by no other model."),
    Key::new("source", Text).means(
        "The model's file: a path on this computer, an https link with its sha256 pin, or org/repo:QUANT; on the sglang or vllm engine a repo org/repo or a folder. A change takes effect at the next load.",
    ),
    Key::new("sha256", Text)
        .means("The SHA-256 pin of an https link or a file: 64 hexadecimal digits."),
    Key::new("kind", OneOf(&["chat", "embedding", "classifier"]))
        .said("{at}.kind: one of chat, embedding, classifier")
        .means("chat, embedding or classifier. Left out: embedding for an embedding model's file, else chat."),
    Key::new("description", Text)
        .said("{at}.description: a string")
        .defaults_to("\"\"")
        .means("Text shown with the model in the model list."),
    Key::new("thinking", OneOf(&super::super::model::THINKING_VALUES))
        .said("{at}.thinking: one of never, always, switchable")
        .means(
            "Whether the model thinks: never, always or switchable. Left out: read from the chat template the model server reports at load.",
        ),
    Key::new("max_output", Whole(1, i64::MAX))
        .said("{at}.max_output: a whole number from 1 up, and not above context")
        .means("The longest reply in tokens, as the model list shows it; not above context. Default: none."),
    Key::new("parallel_tool_calls", Bool)
        .said("{at}.parallel_tool_calls: true or false")
        .means(
            "Whether several tool calls are asked for in one reply when the caller does not say. Left out: true for a chat model, false otherwise.",
        ),
    load(
        "context",
        1,
        1_048_576,
        "Context size in tokens, 1 to 1,048,576. Left out: the largest that fits on the graphics card, picked by the Gateway.",
    ),
    load(
        "parallel",
        1,
        64,
        "Request slots, 1 to 64. Left out: the model server's own number.",
    ),
    Key::new("gpu_layers", Custom(values::GPU_LAYERS))
        .defaults_to("\"auto\"")
        .means(
            "Layers on the graphics card: \"auto\" (the Gateway fits them), or a whole number from -1 to 2147483647 chosen by hand.",
        ),
    Key::new("flash_attention", Bool)
        .said("{at}: `flash_attention` must be true or false")
        .defaults_to("true")
        .means("Flash attention on or off."),
    Key::new("cache_type_k", Text)
        .said("{at}: `{key}` must be a string")
        .means(
            "Memory format of the conversation memory's keys: f16, bf16, q8_0, q4_0, q4_1, q5_0, q5_1, iq4_nl or f32 (other text is not passed). Left out: the model server's own (f16).",
        ),
    Key::new("cache_type_v", Text)
        .said("{at}: `{key}` must be a string")
        .means(
            "Memory format of the conversation memory's values, as cache_type_k. Left out: the model server's own (f16).",
        ),
    load(
        "n_batch",
        1,
        65_536,
        "Batch size, 1 to 65536. Left out: the model server's own.",
    ),
    load(
        "n_ubatch",
        1,
        65_536,
        "Micro-batch size, 1 to 65536. Left out: the model server's own.",
    ),
    load(
        "ctx_checkpoints",
        0,
        256,
        "Conversation checkpoints, 0 (off) to 256. Left out: the model server's own.",
    ),
    load(
        "cache_ram",
        -1,
        1_048_576,
        "Prompt cache size in MiB: -1 (no limit), 0 (off) or up to 1048576. Left out: the model server's own.",
    ),
    Key::new("memory_mapping", Custom(values::MEMORY_MAPPING))
        .defaults_to("\"auto\"")
        .means(
            "How the model file is held in memory: auto, none, mmap, mlock, mmap-mlock or direct-io (any letter case, spaces around ignored).",
        ),
    Key::new("chat_template", Custom(values::CHAT_TEMPLATE)).means(
        "A chat template as text, at most 524,288 bytes, used in place of the model's own; blank means not set.",
    ),
    Key::new("chat_template_file", Text)
        .said("{at}: `{key}` must be a string")
        .means(
            "A chat template file on this computer, used in place of the model's own; blank means not set.",
        ),
    load(
        "n_predict",
        -1,
        MAX,
        "The longest reply the model server writes, -1 (no limit) to 2147483647. Left out: not passed.",
    ),
    Key::new("extra_args", TextList)
        .defaults_to("[]")
        .means("Extra model server options, a list of text, given last so they win."),
    Key::new("env", TextTable)
        .said("{at}.env must be a table of text values")
        .defaults_to("{}")
        .by_hand()
        .means(
            "Extra environment variables for the model server, a table of text. Changed only by editing gateway.toml, at the next start; its values show as \"***\".",
        ),
    Key::new("reasoning_budget", Custom(values::REASONING_BUDGET))
        .defaults_to("-1")
        .means("The thinking budget in tokens: -1 (no limit) to 2147483647."),
    Key::new(
        "reasoning_budget_message",
        Custom(values::REASONING_BUDGET_MESSAGE),
    )
    .means(
        "The text the model server writes when the thinking budget runs out, at most 8192 bytes. Default: none.",
    ),
    load(
        "n_cpu_moe",
        0,
        MAX,
        "Experts of a mixture-of-experts model kept in the computer's memory, from 0 up. Default: none.",
    ),
    Key::new("gpus", Custom(values::GPUS)).means(
        "The graphics cards the model runs on, by their numbers; empty or left out lets the model server decide.",
    ),
    Key::new("tensor_split", Custom(values::TENSOR_SPLIT)).means(
        "Each card's share of the model, in gpus order (over every card when gpus is empty). Default: none.",
    ),
    Key::new("adapters", Custom(values::ADAPTERS)).means(
        "Fine-tune adapters, at most 8: a list of { path, scale } tables, each path once and 1 to 512 characters (spaces around not counted), scale from 0 to 2 (left out 1). Default: none.",
    ),
    Key::new("speculative", Table(SPECULATIVE))
        .means("Helper-model decoding: how the model server drafts tokens ahead."),
    Key::new("images", Bool)
        .said("{at}: `images` must be true or false")
        .defaults_to("true")
        .means("false turns the model's pictures off without removing its projector."),
    Key::new("multimodal_projector", Table(PROJECTOR))
        .means("The projector a vision or audio model needs beside its model file."),
    Key::new("engine", OneOf(&["llama-cpp", "sglang", "vllm", "npu"]))
        .said("{at}.engine: one of llama-cpp, sglang, vllm, npu")
        .defaults_to("\"llama-cpp\"")
        .means("Which engine runs the model: llama-cpp, sglang, vllm or npu."),
    sampling(
        "default_temperature",
        (0.0, 2.0),
        "{at}.{key}: a number from 0 to 2",
        "The model's own temperature, 0 to 2, for a request that gives none. Default: none.",
    ),
    sampling(
        "default_top_p",
        (0.0, 1.0),
        "{at}.{key}: a number from 0 to 1",
        "The model's own top_p, 0 to 1, for a request that gives none. Default: none.",
    ),
    Key::new("default_top_k", Whole(-1, 100))
        .said("{at}.{key}: a whole number from -1 to 100")
        .means("The model's own top_k, a whole number from -1 to 100, for a request that gives none. Default: none."),
    sampling(
        "default_min_p",
        (0.0, 1.0),
        "{at}.{key}: a number from 0 to 1",
        "The model's own min_p, 0 to 1, for a request that gives none. Default: none.",
    ),
    sampling(
        "default_presence_penalty",
        (0.0, 2.0),
        "{at}.{key}: a number from 0 to 2",
        "The model's own presence penalty, 0 to 2, for a request that gives none. Default: none.",
    ),
    sampling(
        "default_repetition_penalty",
        (1.0, 2.0),
        "{at}.{key}: a number from 1 to 2",
        "The model's own repetition penalty, 1 to 2, for a request that gives none; sent as repeat_penalty. Default: none.",
    ),
    kept("vram_gb", NUMBER, "The existing format's memory estimate; accepted and kept, with no effect."),
    kept("dominion", Text, "The existing format's dominion; accepted and kept, with no effect."),
    kept("effort_levels", TextList, "The existing format's effort levels; accepted and kept, with no effect."),
    kept("default_effort", Text, "The existing format's default effort; accepted and kept, with no effect."),
    kept("adaptive_thinking", Bool, "The existing format's adaptive thinking; accepted and kept, with no effect."),
    kept("voices", TextList, "The existing format's voices; accepted and kept, with no effect."),
    kept("provider", Text, "The existing format's provider; accepted and kept, with no effect."),
];
