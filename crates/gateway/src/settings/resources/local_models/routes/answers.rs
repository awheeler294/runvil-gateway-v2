//! The local model routes' answers and the bodies they take, as the
//! OpenAPI document describes them (E-1.8). Split from
//! `local_models/routes.rs` to keep it under 500 lines.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::settings::resources::local_models::{Item, Removed};
use crate::settings::stage::dry_run::DryRunAnswer;

/// An entry, or a merge patch of one, sent to a write, for the OpenAPI
/// document only: the routes read the body themselves.
#[derive(Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(
    rename = "LocalModelValues",
    description = "A [[local_model]] entry's keys, as get_config's config has them (name, source, load settings, sampling defaults, companions)."
)]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes read the body themselves"
)]
pub(crate) struct EntryValues(Map<String, Value>);

/// The list (E-1.8).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "LocalModels")]
pub(crate) struct ListAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    pub(super) revision: String,
    /// The entries in file order, then those the staged edit removes.
    pub(super) local_models: Vec<Item>,
}

/// One entry (E-1.8).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "LocalModel")]
pub(crate) struct OneAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    pub(super) revision: String,
    /// The entry as it will be once applied.
    pub(super) local_model: Item,
    /// The entry as in effect now; null when it does not run.
    pub(super) running: Option<Map<String, Value>>,
}

/// A read's answers.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "LocalModelsRead")]
pub(crate) enum ReadAnswer {
    /// Every entry.
    List(ListAnswer),
    /// The one `?name=` names.
    One(OneAnswer),
}

/// A write's answer (E-1.6).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "LocalModelStaged")]
pub(crate) struct StagedAnswer {
    /// Each staged file written.
    pub(super) staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    pub(super) revision: String,
    /// The entry as staged.
    pub(super) local_model: Item,
}

/// A removal's answer (E-1.8).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "LocalModelRemovedStaged")]
pub(crate) struct RemovedAnswer {
    /// Each staged file written.
    pub(super) staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    pub(super) revision: String,
    /// The entry removed, the profiles changed and the aliases removed.
    pub(super) removed: Removed,
}

/// A write's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "LocalModelWriteResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes answer each kind themselves"
)]
pub(crate) enum WriteResult {
    /// The entry is staged.
    Staged(StagedAnswer),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}

/// A removal's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "LocalModelRemoveResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes answer each kind themselves"
)]
pub(crate) enum RemoveResult {
    /// The removal is staged.
    Removed(RemovedAnswer),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}
