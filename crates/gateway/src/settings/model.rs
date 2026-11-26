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
    /// (S-18.2), a file on this computer, or an `https` link (S-18.37).
    pub(crate) source: String,
    /// `sha256`, the pin an `https` link's file or a file on this computer
    /// is checked against (S-18.37); `None` when left out. Checked as
    /// [`super::pins`] says, and read without surrounding spaces (D-144),
    /// so every check of the file compares the trimmed pin.
    #[serde(default, deserialize_with = "trimmed")]
    pub(crate) sha256: Option<String>,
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
    /// `parallel`, the request slots (S-11.5); `None` when left out.
    #[serde(default)]
    pub(crate) parallel: Option<u32>,
    /// `gpu_layers` (S-11.6, S-10.29).
    #[serde(default)]
    pub(crate) gpu_layers: GpuLayers,
    /// `flash_attention` (S-11.8, S-11.25); `None` when left out. Read it
    /// with [`LocalModel::flash_attention`].
    #[serde(default)]
    pub(crate) flash_attention: Option<bool>,
    /// `n_predict`, the longest reply (S-11.25); `None` when left out.
    #[serde(default)]
    pub(crate) n_predict: Option<i64>,
    /// `chat_template_file`, a chat template file for the model server
    /// (S-11.19); `None` when left out. Read it with
    /// [`LocalModel::template_file`].
    #[serde(default)]
    pub(crate) chat_template_file: Option<Written>,
}

/// `gpu_layers` as read (S-11.1, S-11.6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "LayersValue")]
pub(crate) enum GpuLayers {
    /// `"auto"` or left out: section 12's fitting places the model.
    #[default]
    Auto,
    /// `-1`: llama.cpp places the model alone (S-10.29).
    LlamaCpp,
    /// A whole number from 0 up: layers chosen by hand.
    Layers(u32),
}

impl GpuLayers {
    /// The setting as S-13.35's rule reads it: `None` for `"auto"`, else
    /// the number.
    pub(crate) fn setting(self) -> Option<i64> {
        match self {
            Self::Auto => None,
            Self::LlamaCpp => Some(-1),
            Self::Layers(layers) => Some(i64::from(layers)),
        }
    }
}

/// `gpu_layers` as written, once [`super::values::gpu_layers`] has checked
/// it: `"auto"`, or a whole number from -1 to 2147483647.
#[derive(Deserialize)]
#[serde(untagged)]
enum LayersValue {
    /// A number.
    Number(i64),
    /// Text: `"auto"`.
    Text(IgnoredAny),
}

impl From<LayersValue> for GpuLayers {
    fn from(value: LayersValue) -> Self {
        match value {
            LayersValue::Number(-1) => Self::LlamaCpp,
            LayersValue::Number(layers) => u32::try_from(layers).map_or(Self::Auto, Self::Layers),
            LayersValue::Text(_) => Self::Auto,
        }
    }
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

    /// Whether the entry wants flash attention (S-11.8): `true` unless
    /// `flash_attention = false` (S-11.25).
    pub(crate) fn flash_attention(&self) -> bool {
        self.flash_attention != Some(false)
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

/// An optional text read without surrounding spaces.
fn trimmed<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let text: Option<String> = Option::deserialize(deserializer)?;
    Ok(text.map(|text| text.trim().to_owned()))
}

#[cfg(test)]
#[path = "model-tests.rs"]
mod tests;
