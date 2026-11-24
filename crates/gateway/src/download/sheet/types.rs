//! The Runvil cloud model sheet's types (C-14.1, C-14.2, R-69), written so
//! that the schema made from them has the same `$defs` as the one
//! `runvil-cloud-providers` derives from its own types for schema version
//! 1 (their `schema/sheet.schema.json`, saved beside this file as
//! `publisher-schema.json` from commit e05bb11f; decision 433). The doc
//! comments are the schema's descriptions, word for word.

use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

/// The schema of the sheet's types, as committed in
/// `docs/sheet.schema.json` (checked by its tests).
#[cfg(test)]
pub(crate) fn schema() -> serde_json::Value {
    let generator = schemars::generate::SchemaSettings::draft2020_12().into_generator();
    generator.into_root_schema_for::<Sheet>().to_value()
}

/// A date written `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Date(String);

impl JsonSchema for Date {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Date".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type": "string", "format": "date"})
    }
}

/// A time written in RFC 3339.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct DateTime(pub(crate) String);

impl JsonSchema for DateTime {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        "DateTime".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type": "string", "format": "date-time"})
    }
}

/// A date or nothing, written as the publisher's schema writes it.
fn nullable_date(_: &mut SchemaGenerator) -> Schema {
    json_schema!({"anyOf": [{"type": "string", "format": "date"}, {"type": "null"}]})
}

/// A time or nothing, written as the publisher's schema writes it.
fn nullable_date_time(_: &mut SchemaGenerator) -> Schema {
    json_schema!({"anyOf": [{"type": "string", "format": "date-time"}, {"type": "null"}]})
}

/// The sheet envelope: one atomic snapshot of every provider's models.
/// Future additive fields are marked `#[serde(default)]` so a lagging
/// reader survives them; `schema_version` bumps only on removals and
/// renames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Sheet {
    /// Bumped on breaking change. Stays 1: additive fields are marked
    /// `#[serde(default)]`; the bump is reserved for removals and renames.
    #[schemars(extend("const" = 1))]
    pub(crate) schema_version: u32,
    /// RFC 3339; always this run's time.
    pub(crate) generated_at: DateTime,
    /// Keyed by provider name, e.g. "anthropic".
    pub(crate) providers: BTreeMap<String, ProviderSlice>,
}

/// One provider's slice of the sheet. Self-describing: the descriptor's
/// public fields are copied in at build time so consumers can render a
/// provider dropdown from the sheet alone. Future additive fields are
/// marked `#[serde(default)]`; the schema version bump is reserved for
/// removals and renames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct ProviderSlice {
    /// UI-facing name, e.g. "Anthropic".
    pub(crate) display_name: String,
    /// The provider's tier, a curated product opinion.
    pub(crate) tier: Tier,
    /// Freshness of this slice.
    pub(crate) status: SliceStatus,
    /// Last fresh fetch; absent for `static` slices.
    #[schemars(required, schema_with = "nullable_date_time")]
    pub(crate) fetched_at: Option<DateTime>,
    /// The base URL of the provider's OpenAI-compatible chat API - the
    /// value an `[[endpoint]]` needs - or `None` when the provider has
    /// no such API.
    pub(crate) openai_base_url: Option<String>,
    /// The provider's environment variables, copied from the descriptor
    /// at build time so a consumer can render from the sheet alone.
    pub(crate) env_vars: Vec<EnvVar>,
    /// The provider's normalized model entries.
    pub(crate) models: Vec<ModelEntry>,
}

/// Curated product opinion, not a vendor fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Tier {
    /// The frontier providers.
    Prime,
    /// Credible challengers.
    Subprime,
    /// Specialized or regional providers.
    Niche,
    /// Resellers of other providers' models.
    Aggregator,
}

/// Freshness of one provider's slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SliceStatus {
    /// Fetched fresh this run.
    Ok,
    /// Copied verbatim from the previous sheet after a failed fetch.
    Stale,
    /// No previous slice and the fetch failed; `models` is empty.
    Unavailable,
    /// Curated by hand; never fetched.
    Static,
}

/// One environment variable a provider reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct EnvVar {
    /// The variable name, e.g. "ANTHROPIC_API_KEY".
    pub(crate) name: String,
    /// How the variable is used.
    pub(crate) role: EnvRole,
    /// The value the provider assumes when the variable is unset.
    pub(crate) default: Option<String>,
}

/// How a provider uses an environment variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EnvRole {
    /// A credential: the variable holds API key material.
    Key,
    /// Configuration: the variable selects a region, endpoint, or similar.
    Config,
}

/// One normalized model entry. Future additive fields are marked
/// `#[serde(default)]`; the schema version bump is reserved for removals
/// and renames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the publisher's shape, matched field for field (C-14.2)"
)]
pub(crate) struct ModelEntry {
    /// The upstream slug.
    pub(crate) id: String,
    /// UI-facing name.
    pub(crate) display_name: String,
    /// The UI's first grouping level, e.g. "claude-opus", "gpt-5.4".
    pub(crate) family: String,
    /// The canonical alias this entry is a dated snapshot or SKU variant
    /// of; set only when that alias exists in the same provider's list.
    pub(crate) variant_of: Option<String>,
    /// The stripped suffix, e.g. `2026-03-05`, `free`, `batch`, for the
    /// UI's expander label.
    pub(crate) variant: Option<String>,
    /// The workload: chat, embedding, classifier, speech (TTS),
    /// transcription (STT), image, video.
    #[serde(default)]
    pub(crate) kind: ModelKind,
    /// Optional: the IDs-only providers omit it.
    pub(crate) context_window: Option<u32>,
    /// Optional maximum completion tokens.
    pub(crate) max_output: Option<u32>,
    /// The provider's own language codes, passed through as reported;
    /// empty when unknown or not applicable.
    pub(crate) languages: Vec<String>,
    /// Accepts image input.
    pub(crate) images: bool,
    /// Accepts PDF input.
    pub(crate) pdf_input: bool,
    /// Accepts video input.
    pub(crate) video_input: bool,
    /// Accepts audio input.
    pub(crate) audio_input: bool,
    /// Supports batch submission.
    pub(crate) batch: bool,
    /// Returns grounded citations.
    pub(crate) citations: bool,
    /// Can execute code server-side.
    pub(crate) code_execution: bool,
    /// Honors response schemas.
    pub(crate) structured_outputs: bool,
    /// Emits tool calls.
    pub(crate) tool_calling: bool,
    /// Reasoning capability.
    pub(crate) thinking: Thinking,
    /// The provider's own level names, e.g. `["low", "high", "max"]`;
    /// never mapped to a cross-provider scale.
    pub(crate) effort_levels: Vec<String>,
    /// The provider's own default level name.
    pub(crate) default_effort: Option<String>,
    /// Normalized to per-million-token units.
    pub(crate) pricing: Option<Pricing>,
    /// Sunset information, when the provider reports it.
    pub(crate) deprecation: Option<Deprecation>,
    /// Optional: not every provider reports it. Absent reads as `None`, so
    /// the field is not required; the writer still emits the key.
    #[serde(default)]
    #[schemars(schema_with = "nullable_date")]
    pub(crate) released_at: Option<Date>,
}

/// The workload a model serves: chat completions, embeddings,
/// classification, speech synthesis, transcription, or image or video
/// generation.
///
/// The kind scopes which configuration fields are meaningful: chat-only
/// fields (for example `thinking`, `default_max_tokens`,
/// `chat_template_file`) are rejected for non-chat kinds at validation,
/// while `context` applies to every kind. The catalog includes the kind so
/// clients can filter before building a request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ModelKind {
    /// Chat completions (`POST /v1/chat/completions`). The default.
    #[default]
    Chat,
    /// Text embeddings.
    Embedding,
    /// Classification / reranking.
    Classifier,
    /// Speech synthesis (`POST /v1/audio/speech`).
    Speech,
    /// Speech-to-text transcription.
    Transcription,
    /// Image generation.
    Image,
    /// Video generation.
    Video,
}

/// Reasoning capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Thinking {
    /// Any reasoning capability at all.
    pub(crate) supported: bool,
    /// Manual budget mode (Anthropic "enabled").
    pub(crate) enabled: bool,
    /// Model-chosen thinking depth.
    pub(crate) adaptive: bool,
}

/// Token pricing, normalized to per-million-token units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Pricing {
    /// ISO 4217, e.g. "USD", "CNY".
    pub(crate) currency: String,
    /// Prompt price per million tokens.
    pub(crate) prompt_per_mtok: f64,
    /// Completion price per million tokens.
    pub(crate) completion_per_mtok: f64,
}

/// Sunset information, when the provider reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Deprecation {
    /// Provider's own lifecycle label, e.g. "LEGACY".
    pub(crate) status: String,
    /// The sunset date, when known. Absent reads as `None`, so the field is
    /// not required; the writer still emits the key.
    #[serde(default)]
    #[schemars(schema_with = "nullable_date")]
    pub(crate) date: Option<Date>,
    /// The successor model id, when named.
    pub(crate) replacement: Option<String>,
}

#[cfg(test)]
#[path = "schema-tests.rs"]
mod tests;
