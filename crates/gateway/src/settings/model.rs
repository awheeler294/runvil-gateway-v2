//! One `[[local_model]]` entry, as far as the MVP reads it (S-2.26, S-9.2,
//! S-11.1), read once [`super::schema`] has checked its values (S-6.21,
//! S-11.2).

use serde::Deserialize;
use serde::de::IgnoredAny;

/// The values `[[local_model]] thinking` may take (S-6.21), as
/// [`super::keys`] checks them.
pub(crate) const THINKING_VALUES: [&str; 3] = ["never", "always", "switchable"];

/// The conversation memory's formats a model server is given (S-11.2).
pub(crate) const MEMORY_FORMATS: [&str; 9] = [
    "f16", "bf16", "q8_0", "q4_0", "q4_1", "q5_0", "q5_1", "iq4_nl", "f32",
];

/// One `[[local_model]]` entry, as far as the MVP reads it. `Default` is an
/// entry with every key left out, an empty name and source.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub(crate) struct LocalModel {
    /// Its name (S-9.8).
    pub(crate) name: String,
    /// Where its file comes from: `org/repo:QUANT` for a Hugging Face model
    /// (S-18.2).
    pub(crate) source: String,
    /// Its context, in tokens; `None` when left out.
    #[serde(default)]
    pub(crate) context: Option<u32>,
    /// `thinking`: `never`, `always` or `switchable` (S-6.21); `None` when
    /// left out. Checked as [`super::keys`] says.
    #[serde(default)]
    pub(crate) thinking: Option<String>,
    /// `cache_type_k`, the memory format of the conversation memory's keys
    /// (S-11.8); `None` when left out.
    #[serde(default)]
    pub(crate) cache_type_k: Option<Written>,
    /// `cache_type_v`, the memory format of its values (S-11.8); `None`
    /// when left out.
    #[serde(default)]
    pub(crate) cache_type_v: Option<Written>,
    /// `kind`: `chat`, `embedding` or `classifier` (S-9.2); `None` when
    /// left out. Checked as [`super::keys`] says.
    #[serde(default)]
    pub(crate) kind: Option<String>,
    /// `description`, for the model list (S-9.2); `None` when left out.
    #[serde(default)]
    pub(crate) description: Option<String>,
    /// `parallel_tool_calls`, for the model list (S-9.2); `None` when left
    /// out.
    #[serde(default)]
    pub(crate) parallel_tool_calls: Option<bool>,
    /// `max_output`, for the model list (S-9.2); `None` when left out.
    #[serde(default)]
    pub(crate) max_output: Option<u64>,
    /// `default_temperature`, for the model list (S-9.2, S-6.9); `None`
    /// when left out.
    #[serde(default)]
    pub(crate) default_temperature: Option<f64>,
}

/// A value written where text belongs: the text, or something else, which
/// is a problem of S-2.4 rather than a file that cannot be read (S-11.2).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "AnyValue")]
pub(crate) enum Written {
    /// Text.
    Text(String),
    /// A number, `true` or `false`, a list or a table.
    NotText,
}

/// Any value, as read.
#[derive(Deserialize)]
#[serde(untagged)]
enum AnyValue {
    /// Text.
    Text(String),
    /// Anything else.
    Other(IgnoredAny),
}

impl From<AnyValue> for Written {
    fn from(value: AnyValue) -> Self {
        match value {
            AnyValue::Text(text) => Self::Text(text),
            AnyValue::Other(_) => Self::NotText,
        }
    }
}

impl LocalModel {
    /// `cache_type_k` as the model server is given it (S-11.8): surrounding
    /// spaces removed and in lower case, when it is one of
    /// [`MEMORY_FORMATS`]; other text is accepted but not passed (S-11.2).
    pub(crate) fn key_format(&self) -> Option<&'static str> {
        memory_format(self.cache_type_k.as_ref())
    }

    /// `cache_type_v` as [`LocalModel::key_format`] reads `cache_type_k`.
    pub(crate) fn value_format(&self) -> Option<&'static str> {
        memory_format(self.cache_type_v.as_ref())
    }
}

/// The format of [`MEMORY_FORMATS`] that `written` names, if any.
fn memory_format(written: Option<&Written>) -> Option<&'static str> {
    let Some(Written::Text(text)) = written else {
        return None;
    };
    let text = text.trim().to_ascii_lowercase();
    MEMORY_FORMATS
        .into_iter()
        .find(|format| *format == text.as_str())
}
