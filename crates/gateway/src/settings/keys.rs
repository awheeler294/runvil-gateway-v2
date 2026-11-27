//! Every section and key the settings file may hold: the spec's (S-2.21 to
//! S-2.31, and the sections each points to) and every key of the existing
//! format (S-2.32), each with what its value must be and what it means
//! (decision 513). The sections' keys are in [`sections`], the entries'
//! in [`entries`](mod@entries).

mod entries;
mod sections;

use super::schema::Rule::{Number, Whole};
use super::schema::{Key, Rule, Shape};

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

/// Every top-level name the spec gives a shape, in the spec's order: the
/// sections, then the entry lists.
pub(crate) const NAMES: &[&str] = &[
    "server",
    "timeouts",
    "local",
    "downloads",
    "hf",
    "tools",
    "stt",
    "ui",
    "workshop",
    "local_model",
    "model",
    "endpoint",
    "alias",
    "stt_model",
    "profile",
    "dominion",
];

/// How the top-level name `name` is written, if the spec names it.
pub(crate) fn shape(name: &str) -> Option<Shape> {
    Some(match name {
        "server" => Shape::Section(sections::SERVER),
        "timeouts" => Shape::Section(sections::TIMEOUTS),
        "local" => Shape::Section(sections::LOCAL),
        "downloads" => Shape::Section(sections::DOWNLOADS),
        "hf" => Shape::Section(sections::HF),
        "tools" => Shape::Section(sections::TOOLS),
        "stt" => Shape::Section(sections::STT),
        "ui" => Shape::Section(sections::UI),
        "workshop" => Shape::Section(sections::WORKSHOP),
        "dominion" => entries(entries::DOMINION, "id", &[]),
        "endpoint" => entries(entries::ENDPOINT, "id", &[]),
        "model" => entries(entries::MODEL, "name", &["name"]),
        "local_model" => entries(entries::LOCAL_MODEL, "name", &["name", "source"]),
        "alias" => entries(entries::ALIAS, "name", &["name", "model"]),
        "stt_model" => entries(entries::STT_MODEL, "name", &["name", "role", "source"]),
        "profile" => entries(entries::PROFILE, "name", &["name"]),
        _ => return None,
    })
}

/// What the top-level name `name` means (decision 513), if the spec names
/// it; `config-version` included.
pub(crate) fn meaning(name: &str) -> Option<&'static str> {
    Some(match name {
        super::schema::VERSION => "The settings file's format version; it must be 0.",
        "server" => "How the Gateway listens and who may call it.",
        "timeouts" => "Time limits on loads and replies, in whole seconds.",
        "local" => "Local models: folders, the model server, loading and unloading.",
        "downloads" => "Where and how models are downloaded.",
        "hf" => "Hugging Face: its address, its cache and the token.",
        "tools" => "Tools the Gateway serves to programs: the web search.",
        "stt" => "Live transcription's tuning.",
        "ui" => "The Settings page's own settings.",
        "workshop" => "The existing format's Workshop section; accepted and kept, with no effect.",
        "local_model" => {
            "Local models with settings of their own (load settings, sampling defaults, companions), one entry each."
        }
        "model" => "Online models, one entry each, served through a provider connection.",
        "endpoint" => "Provider connections to online providers, one entry each.",
        "alias" => "Extra names for models, one entry each.",
        "stt_model" => "Speech models for live transcription, one entry each.",
        "profile" => "Profiles: the models loaded at start-up, one entry each.",
        "dominion" => "The existing format's dominions; accepted and kept, with no effect.",
        _ => return None,
    })
}

#[cfg(test)]
#[path = "keys-tests.rs"]
mod tests;
