//! A local model's own fields in `GET /v1/models` (S-9.2, C-5.1): its
//! `kind`, `description` and the capability fields its `[[local_model]]`
//! entry sets. A model found on disk has no entry and takes the defaults:
//! `chat`, `""`, parallel tool calls (`true`, D-116, D-141), and no
//! `max_output` or `default_temperature`.
//!
//! `images` is always `false` until pictures work (feature 19). Without a
//! `kind` key, S-9.16's embedding rules decide from what the load read of
//! the model's file ([`FileFacts`], decision 506). Embedding and classifier
//! models never think (S-6.21, [`crate::llama::template::Thinking::of`]).

use crate::settings::LocalModel;

/// What a local model is for (S-9.2): the entry's `kind`, else `chat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ModelKind {
    /// A chat model.
    #[default]
    Chat,
    /// An embedding model.
    Embedding,
    /// A classifier (section 15).
    Classifier,
}

impl ModelKind {
    /// The kind `written` names (already checked, S-9.2); `chat` when left
    /// out.
    pub(crate) fn of(written: Option<&str>) -> Self {
        match written {
            Some("embedding") => Self::Embedding,
            Some("classifier") => Self::Classifier,
            _ => Self::Chat,
        }
    }

    /// Its name in the list.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Embedding => "embedding",
            Self::Classifier => "classifier",
        }
    }

    /// Whether models of this kind never think (S-6.21: embedding and
    /// rerank models).
    pub(crate) fn never_thinks(self) -> bool {
        matches!(self, Self::Embedding | Self::Classifier)
    }
}

/// What a load read of a model's file for the list (S-9.2, S-9.16,
/// decision 506), so the list never reads a file (S-9.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileFacts {
    /// Whether S-9.16's rules make it an embedding model by its file and
    /// names (its entry's `kind`, when set, comes first: [`Fields::of`]).
    pub(crate) embedding: bool,
    /// Its quant, when known.
    pub(crate) quant: Option<String>,
    /// The context length in its file's header, when above 0.
    pub(crate) native_context: Option<u64>,
}

/// A local model's list fields from its entry (S-9.2).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Fields {
    /// `kind`.
    pub(crate) kind: ModelKind,
    /// `description`; `""` when the entry sets none.
    pub(crate) description: String,
    /// The entry's own `parallel_tool_calls`; `None` when it sets none.
    /// Listed as [`Fields::parallel_tool_calls`] says; a chat with tools
    /// sends it when the caller does not say (S-5.13).
    pub(crate) parallel_tool_calls: Option<bool>,
    /// `max_output`, listed only when set.
    pub(crate) max_output: Option<u64>,
    /// `default_temperature`, listed only when set.
    pub(crate) default_temperature: Option<f64>,
}

impl Fields {
    /// The list fields `model`'s entry gives; without a `kind` key, an
    /// `embedding` model by its file (S-9.16) is listed as one.
    pub(crate) fn of(model: &LocalModel, embedding: bool) -> Self {
        let kind = match model.kind.as_deref() {
            None if embedding => ModelKind::Embedding,
            written => ModelKind::of(written),
        };
        Self {
            kind,
            description: model.description.clone().unwrap_or_default(),
            parallel_tool_calls: model.parallel_tool_calls,
            max_output: model.max_output,
            default_temperature: model.default_temperature,
        }
    }

    /// `parallel_tool_calls` in the list (S-9.2, D-141): the entry's key;
    /// when not set, `true` for a `chat` model (D-116) and `false` for an
    /// `embedding` or `classifier` model, which makes no tool calls.
    pub(crate) fn parallel_tool_calls(&self) -> bool {
        self.parallel_tool_calls
            .unwrap_or(self.kind == ModelKind::Chat)
    }
}

#[cfg(test)]
#[path = "fields-tests.rs"]
mod tests;
