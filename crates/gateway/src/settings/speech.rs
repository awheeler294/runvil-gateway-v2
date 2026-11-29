//! Live transcription's settings in effect (S-23.2, S-23.3): `[stt]` and
//! the `[[stt_model]]` entries, read once [`super::schema`] and
//! [`super::rules`] have checked them. They take effect at the next start
//! (S-23.5): speech loads once per start, from the profile chosen then
//! ([`Settings::speech_models`]); the start-up local loads leave speech
//! models out ([`Settings::start_up_models`]).

use toml::{Table, Value};

use super::Settings;

/// `[stt] whisper_backend` (S-23.2): which build of the speech runtime to
/// use (S-23.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Backend {
    /// The CUDA build when this computer can run it, else the CPU build.
    #[default]
    Auto,
    /// The CPU build.
    Cpu,
    /// The CUDA build.
    Cuda,
}

/// `[stt]` in effect (S-23.2), each key's default when left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stt {
    /// `window_seconds`: seconds of the latest audio in each pass.
    pub(crate) window_seconds: u64,
    /// `interval_ms`: milliseconds between passes while a take records.
    pub(crate) interval_ms: u64,
    /// `vocabulary`: words both passes are steered toward.
    pub(crate) vocabulary: Vec<String>,
    /// `whisper_backend`.
    pub(crate) backend: Backend,
}

impl Stt {
    /// `[stt]` as the checked `section` gives it; the defaults without one.
    pub(crate) fn of(section: Option<&Table>) -> Self {
        let get = |key: &str| section.and_then(|section| section.get(key));
        // A value below 1 is a problem already (S-23.2).
        let whole = |key: &str, default: u64| {
            get(key)
                .and_then(Value::as_integer)
                .and_then(|value| u64::try_from(value).ok())
                .unwrap_or(default)
        };
        Self {
            window_seconds: whole("window_seconds", 15),
            interval_ms: whole("interval_ms", 500),
            vocabulary: get("vocabulary").and_then(Value::as_array).map_or_else(
                Vec::new,
                |words| {
                    words
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                },
            ),
            backend: match get("whisper_backend").and_then(Value::as_str) {
                Some("cpu") => Backend::Cpu,
                Some("cuda") => Backend::Cuda,
                _ => Backend::Auto,
            },
        }
    }
}

/// A speech model's `role` (S-23.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// Transcribes while a take is still recording.
    Interim,
    /// Transcribes finished stretches of audio again, more accurately.
    Final,
}

/// One `[[stt_model]]` entry (S-23.3): what the speech load needs of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpeechModel {
    /// `name`: the name profiles use, and its `id` in the model list.
    pub(crate) name: String,
    /// `role`.
    pub(crate) role: Role,
    /// `source`: an `https` link or a file on this computer.
    pub(crate) source: String,
    /// `sha256` without surrounding spaces (as S-18.37); `None` when left
    /// out.
    pub(crate) sha256: Option<String>,
}

/// The checked `[[stt_model]]` `entries`, in the file's order.
pub(crate) fn models(entries: &[Table]) -> Vec<SpeechModel> {
    fn text<'e>(entry: &'e Table, key: &str) -> Option<&'e str> {
        entry.get(key).and_then(Value::as_str)
    }
    entries
        .iter()
        .map(|entry| SpeechModel {
            name: text(entry, "name").unwrap_or_default().to_owned(),
            role: match text(entry, "role") {
                Some("final") => Role::Final,
                _ => Role::Interim,
            },
            source: text(entry, "source").unwrap_or_default().to_owned(),
            sha256: text(entry, "sha256").map(|pin| pin.trim().to_owned()),
        })
        .collect()
}

impl Settings {
    /// The speech models the profile `profile` names, in its order
    /// (S-23.3); empty with no profile or no such profile.
    pub(crate) fn speech_models(&self, profile: Option<&str>) -> Vec<SpeechModel> {
        self.profiles
            .iter()
            .find(|entry| Some(entry.name.as_str()) == profile)
            .map_or(&[][..], |entry| entry.models.as_slice())
            .iter()
            .filter_map(|name| self.stt_models.iter().find(|model| model.name == *name))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
#[path = "speech-tests.rs"]
mod tests;
