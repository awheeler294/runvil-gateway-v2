//! One `[[local_model]]` entry, as far as the MVP reads it (S-2.26, S-9.2,
//! S-11.1), read once [`super::schema`] has checked its values (S-6.21,
//! S-11.2).

use std::fmt;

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
    /// `n_batch`, the batch size (S-11.9); `None` when left out.
    #[serde(default)]
    pub(crate) n_batch: Option<u32>,
    /// `n_ubatch`, the micro-batch size (S-11.9); `None` when left out.
    #[serde(default)]
    pub(crate) n_ubatch: Option<u32>,
    /// `ctx_checkpoints`, the conversation checkpoints (S-11.9); `None`
    /// when left out.
    #[serde(default)]
    pub(crate) ctx_checkpoints: Option<u32>,
    /// `cache_ram`, the prompt cache size in MiB (S-11.9); `None` when left
    /// out.
    #[serde(default)]
    pub(crate) cache_ram: Option<i64>,
    /// `memory_mapping` (S-11.10); `None` when left out. Read it with
    /// [`LocalModel::memory_mapping`].
    #[serde(default)]
    pub(crate) memory_mapping: Option<Written>,
    /// `chat_template_file`, a chat template file for the model server
    /// (S-11.19); `None` when left out. Read it with
    /// [`LocalModel::template_file`].
    #[serde(default)]
    pub(crate) chat_template_file: Option<Written>,
    /// `chat_template`, a chat template as text (S-11.18); `None` when
    /// left out. Read it with [`LocalModel::chat_template`].
    #[serde(default)]
    pub(crate) chat_template: Option<Written>,
    /// `extra_args`, the extra model server options given last (S-11.3);
    /// empty when left out. Items that are not text are a problem of
    /// S-2.4 and are not read.
    #[serde(default, deserialize_with = "text_list")]
    pub(crate) extra_args: Vec<String>,
    /// `env`, the model server's extra environment variables (S-11.23);
    /// empty when left out.
    #[serde(default)]
    pub(crate) env: ModelEnv,
}

/// A model's `env` (S-11.23): its variables in name order, each with its
/// text value. Values that are not text are a problem of S-2.4 and are not
/// read. Its debug output names the variables only, since a value may be a
/// key (D-146).
#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "AnyTable")]
pub(crate) struct ModelEnv(Vec<(String, String)>);

impl ModelEnv {
    /// Its variables and values, in name order.
    pub(crate) fn iter(&self) -> std::slice::Iter<'_, (String, String)> {
        self.0.iter()
    }

    /// Whether it sets the variable `name` (in any letter case on
    /// Windows, where variable names are read so).
    pub(crate) fn sets(&self, name: &str) -> bool {
        self.0.iter().any(|(set, _)| same_variable(set, name))
    }
}

impl fmt::Debug for ModelEnv {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_map()
            .entries(self.0.iter().map(|(name, _)| (name, "***")))
            .finish()
    }
}

/// Whether the environment variable names `one` and `other` are the same
/// variable: in any letter case on Windows, exactly elsewhere.
pub(crate) fn same_variable(one: &str, other: &str) -> bool {
    if cfg!(windows) {
        one.eq_ignore_ascii_case(other)
    } else {
        one == other
    }
}

/// Any value where a table belongs: its text values, in name order.
#[derive(Deserialize)]
#[serde(untagged)]
enum AnyTable {
    /// A table.
    Table(std::collections::BTreeMap<String, AnyValue>),
    /// Anything else.
    Other(IgnoredAny),
}

impl From<AnyTable> for ModelEnv {
    fn from(value: AnyTable) -> Self {
        let AnyTable::Table(table) = value else {
            return Self::default();
        };
        Self(
            table
                .into_iter()
                .filter_map(|(name, value)| match value {
                    AnyValue::Text(text) => Some((name, text)),
                    AnyValue::Other(_) => None,
                })
                .collect(),
        )
    }
}

/// A list of text, its items that are not text left out; anything else
/// than a list reads as an empty one.
fn text_list<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    /// A list, or anything else.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum AnyList {
        /// A list.
        List(Vec<AnyValue>),
        /// Anything else.
        Other(IgnoredAny),
    }
    Ok(match AnyList::deserialize(deserializer)? {
        AnyList::List(items) => items
            .into_iter()
            .filter_map(|item| match item {
                AnyValue::Text(text) => Some(text),
                AnyValue::Other(_) => None,
            })
            .collect(),
        AnyList::Other(_) => Vec::new(),
    })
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

    /// `chat_template` as S-11.18 reads it: the text, unless blank or only
    /// spaces (not set) or not text (a problem of S-11.2 already).
    pub(crate) fn chat_template(&self) -> Option<&str> {
        match &self.chat_template {
            Some(Written::Text(text)) if !text.trim().is_empty() => Some(text),
            Some(Written::Text(_) | Written::NotText) | None => None,
        }
    }

    /// `memory_mapping` as S-11.10 reads it: `none`, `mmap`, `mlock`,
    /// `mmap-mlock` or `direct-io`, surrounding spaces removed and in lower
    /// case; `None` for `auto` and when left out (or not one of them, a
    /// problem of S-11.2 already).
    pub(crate) fn memory_mapping(&self) -> Option<&'static str> {
        const MAPPINGS: [&str; 5] = ["none", "mmap", "mlock", "mmap-mlock", "direct-io"];
        let Some(Written::Text(text)) = &self.memory_mapping else {
            return None;
        };
        let text = text.trim().to_ascii_lowercase();
        MAPPINGS
            .into_iter()
            .find(|mapping| *mapping == text.as_str())
    }
}

/// How `[local]` says model files are held in memory (S-2.23, S-11.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hold {
    /// `[local] pin_in_memory`: keep models in memory.
    pub(crate) pin_in_memory: bool,
    /// `[local] reserve_ram`: whether a model file may be locked into the
    /// computer's memory.
    pub(crate) reserve_ram: bool,
}

impl Default for Hold {
    /// Both left out: not pinned, and memory may be reserved.
    fn default() -> Self {
        Self {
            pin_in_memory: false,
            reserve_ram: true,
        }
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
