//! A local model's own fields in `GET /v1/models` (S-9.2, C-5.1): its
//! `kind`, `description` and the capability fields its `[[local_model]]`
//! entry sets. A model found on disk has no entry and takes the defaults:
//! `chat`, `""`, no parallel tool calls, and no `max_output` or
//! `default_temperature`.
//!
//! `images` is always `false` until pictures work (feature 19), and `kind`
//! comes only from the entry (S-9.16's embedding rules are not yet used by
//! the list). Embedding and classifier models never think (S-6.21,
//! [`crate::llama::template::Thinking::of`]).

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

/// A local model's list fields from its entry (S-9.2).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Fields {
    /// `kind`.
    pub(crate) kind: ModelKind,
    /// `description`; `""` when the entry sets none.
    pub(crate) description: String,
    /// `parallel_tool_calls`; `false` when the entry sets none.
    pub(crate) parallel_tool_calls: bool,
    /// `max_output`, listed only when set.
    pub(crate) max_output: Option<u64>,
    /// `default_temperature`, listed only when set.
    pub(crate) default_temperature: Option<f64>,
}

impl Fields {
    /// The list fields `model`'s entry gives.
    pub(crate) fn of(model: &LocalModel) -> Self {
        Self {
            kind: ModelKind::of(model.kind.as_deref()),
            description: model.description.clone().unwrap_or_default(),
            parallel_tool_calls: model.parallel_tool_calls.unwrap_or(false),
            max_output: model.max_output,
            default_temperature: model.default_temperature,
        }
    }
}

#[cfg(test)]
#[path = "fields-tests.rs"]
mod tests;
