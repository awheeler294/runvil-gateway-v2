//! The other entries' keys: `[[dominion]]`, `[[endpoint]]`, `[[model]]`
//! (with its `capabilities` table), `[[alias]]`, `[[stt_model]]` and
//! `[[profile]]`, each with its meaning in the spec's words (decision 513)
//! and, where the spec gives one, the fixed value a key left out takes
//! (decision 514). A local model's keys are in [`super::local_model`].

use super::super::schema::Key;
use super::super::schema::Rule::{Bool, Custom, OneOf, Table, Text, TextList, Whole};
use super::super::values;
use super::{NUMBER, SECRET_TEXT, WHOLE, kept};

/// `[[dominion]]`: accepted with no effect (S-2.32).
pub(super) const DOMINION: &[Key] = &[
    kept(
        "id",
        Text,
        "The existing format's dominion name; accepted and kept, with no effect.",
    ),
    kept(
        "kind",
        Text,
        "The existing format's dominion kind; accepted and kept, with no effect.",
    ),
    kept(
        "max_concurrency",
        WHOLE,
        "The existing format's limit on requests at once; accepted and kept, with no effect.",
    ),
    kept(
        "max_queue",
        WHOLE,
        "The existing format's waiting-line limit; accepted and kept, with no effect.",
    ),
    kept(
        "policy",
        Text,
        "The existing format's policy; accepted and kept, with no effect.",
    ),
    kept(
        "fair_scheduling",
        Bool,
        "The existing format's fair queueing switch; accepted and kept, with no effect.",
    ),
    kept(
        "vram_gb",
        NUMBER,
        "The existing format's memory size; accepted and kept, with no effect.",
    ),
];

/// The existing format's dominion on an entry, kept with no effect.
const DOMINION_KEY: Key = kept(
    "dominion",
    Text,
    "The existing format's dominion; accepted and kept, with no effect.",
);

/// `[[endpoint]]` (S-16.1, S-16.24, S-16.39).
pub(super) const ENDPOINT: &[Key] = &[
    Key::new("id", Text).means(
        "The connection's name, not empty and used by no other connection; online models name it in endpoints.",
    ),
    Key::new("protocol", OneOf(&["openai", "anthropic", "gemini"]))
        .said("{at}.protocol: one of openai, anthropic, gemini")
        .defaults_to("\"openai\"")
        .means("How the provider is called: openai (any OpenAI-compatible server), anthropic or gemini."),
    Key::new("base_url", Text).means(
        "The provider's address (for openai, the one /chat/completions hangs off, usually ending in /v1); a trailing / is removed. Changing it clears the connection's key; an address on this computer or the home network can only be written by hand.",
    ),
    Key::new("api_key", Text).said(SECRET_TEXT).secret().means(
        "The provider's key, a secret: text, a ${VAR} reference, or none in the file and a key saved from the Settings page. Default: none.",
    ),
    Key::new("headers", Custom(values::HEADERS)).means(
        "Extra headers sent with every request to the provider, a table of header names to text; their values show as \"***\".",
    ),
    Key::new("enabled", Bool).defaults_to("true").means(
        "Whether the connection is on; while it is off its models are not listed and requests naming them are refused, and its key and models are kept.",
    ),
    DOMINION_KEY,
];

/// The words of the capability fields (S-16.2), the same in the entry
/// and in its `[model.capabilities]` table.
const MAX_OUTPUT: &str = "The longest reply in tokens, shown in the model list; not above context.";
const TEMPERATURE: &str =
    "The model's usual temperature, shown in the model list; it does not change requests.";
const IMAGES: &str = "Whether the model takes pictures, shown in the model list.";
const TOOL_CALLS: &str =
    "Whether the model makes several tool calls in one reply, shown in the model list.";
const EFFORT_LEVELS: &str = "The thinking effort levels the model offers, shown in the model list; needs thinking other than never.";
const DEFAULT_EFFORT: &str =
    "The model's default effort level, shown in the model list; one of effort_levels.";
const ADAPTIVE: &str = "Whether the model chooses how long to think, shown in the model list.";
const VOICES: &str = "The voices a speech model offers; only speech models have it.";
const PROVIDER: &str = "The model's maker, shown in the model list: lower-case letters, digits, \".\", \"_\" and \"-\".";

/// The capability fields of an online model, in its entry or its
/// `[model.capabilities]` table (S-16.2).
const CAPABILITIES: &[Key] = &[
    Key::new("max_output", Whole(1, i64::MAX)).means(MAX_OUTPUT),
    Key::new("default_temperature", NUMBER).means(TEMPERATURE),
    Key::new("images", Bool).means(IMAGES),
    Key::new("parallel_tool_calls", Bool).means(TOOL_CALLS),
    Key::new("effort_levels", TextList).means(EFFORT_LEVELS),
    Key::new("default_effort", Text).means(DEFAULT_EFFORT),
    Key::new("adaptive_thinking", Bool).means(ADAPTIVE),
    Key::new("voices", TextList).means(VOICES),
    Key::new("provider", Custom(values::PROVIDER)).means(PROVIDER),
];

/// `[[model]]` (S-16.2).
pub(super) const MODEL: &[Key] = &[
    Key::new("name", Text).means("The public name requests use; used by no other model."),
    Key::new(
        "kind",
        OneOf(&["chat", "embedding", "classifier", "speech"]),
    )
    .said("{at}.kind: one of chat, embedding, classifier, speech")
    .means("chat, embedding, classifier or speech; a speech model is kept but not listed or served."),
    Key::new("description", Text).means("Text shown with the model in the model list."),
    Key::new("context", Whole(1, i64::MAX))
        .said("{at}.context: a whole number from 1 up")
        .means("The model's context size in tokens, from 1 up."),
    Key::new("thinking", OneOf(&["never", "always", "switchable"]))
        .said("{at}.thinking: one of never, always, switchable")
        .means("Whether the model thinks: never, always or switchable (chat models only)."),
    Key::new("upstream", Text)
        .means("The provider's own name for the model. Left out: the entry's name."),
    Key::new("endpoints", TextList).means(
        "The connections that serve the model, by id, at least one; the first serves every request, the others are kept and not used.",
    ),
    Key::new("max_output", Whole(1, i64::MAX)).means(MAX_OUTPUT),
    Key::new("default_temperature", NUMBER).means(TEMPERATURE),
    Key::new("images", Bool).means(IMAGES),
    Key::new("parallel_tool_calls", Bool).means(TOOL_CALLS),
    Key::new("effort_levels", TextList).means(EFFORT_LEVELS),
    Key::new("default_effort", Text).means(DEFAULT_EFFORT),
    Key::new("adaptive_thinking", Bool).means(ADAPTIVE),
    Key::new("voices", TextList).means(VOICES),
    Key::new("provider", Custom(values::PROVIDER)).means(PROVIDER),
    Key::new("capabilities", Table(CAPABILITIES)).means(
        "The capability fields written as a table, the existing format's other spelling; the same keys as in the entry.",
    ),
    kept(
        "default_max_tokens",
        WHOLE,
        "The existing format's reply length; accepted and kept, with no effect.",
    ),
    kept(
        "tool_dialect",
        Text,
        "The existing format's emulated tools; accepted and kept, with no effect.",
    ),
    DOMINION_KEY,
];

/// `[[alias]]` (S-9.12).
pub(super) const ALIAS: &[Key] = &[
    Key::new("name", Text).means(
        "The extra name: 1 to 64 ASCII letters, digits, '.', '_' or '-', starting with a letter or digit, and not default; at most 100 aliases.",
    ),
    Key::new("model", Text)
        .means("The model the name stands for, 1 to 512 characters; it need not exist."),
];

/// `[[stt_model]]` (S-23.3).
pub(super) const STT_MODEL: &[Key] = &[
    Key::new("name", Text).means("The name profiles use; used by no other model."),
    Key::new("role", OneOf(&["interim", "final"]))
        .said("{at}.role must be interim or final")
        .means(
            "interim transcribes while a take is still recording; final transcribes finished stretches of audio again, more accurately.",
        ),
    Key::new("source", Custom(values::SPEECH_SOURCE))
        .means("An https:// link, or a file on this computer; never a plain http:// link."),
    Key::new("sha256", Custom(values::SHA256)).means(
        "The file's SHA-256 pin: 64 hexadecimal digits, any letter case, spaces around ignored.",
    ),
    kept(
        "vram_gb",
        NUMBER,
        "The existing format's memory estimate; accepted and kept, with no effect.",
    ),
    DOMINION_KEY,
];

/// `[[profile]]` (C-7, S-2.5, S-2.9).
pub(super) const PROFILE: &[Key] = &[
    Key::new("name", Text).means(
        "The profile's name: not empty, no spaces around it, not . or .., no path separator, used once.",
    ),
    Key::new("models", TextList).means(
        "The local and speech models loaded at start-up with this profile, each once; never an online model. A change to the running profile's list takes effect at the next start.",
    ),
];
