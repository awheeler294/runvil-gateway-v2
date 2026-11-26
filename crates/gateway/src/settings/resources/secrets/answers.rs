//! What the secrets' routes answer (E-1.14), and the shapes for the
//! OpenAPI document. Split from `secrets.rs` to keep it under 500 lines.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::settings::resources::named::Pending;
use crate::settings::stage::dry_run::DryRunAnswer;
use crate::settings::view::secrets::Status;

/// One secret as `GET /admin/secrets` shows it (E-1.14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "Secret")]
pub(crate) struct SecretView {
    /// `server.api_key`, `endpoint.<id>.api_key`,
    /// `tools.web_search.api_key` or `hf.token`.
    pub(crate) name: String,
    /// Set, missing or reenter, as it will be once the staged edit is
    /// applied (S-2.12).
    pub(crate) status: Status,
    /// The hint (`sk-…6789`), never the value; null when there is none.
    pub(crate) hint: Option<String>,
    /// The environment variable a `${NAME}` reference names, or null.
    pub(crate) variable: Option<String>,
    /// The models or the feature that use it.
    pub(crate) used_by: Vec<String>,
    /// Whether it can be set or cleared here.
    pub(crate) changeable: bool,
    /// How it differs from what runs now: added, changed, removed or null.
    pub(crate) pending: Option<Pending>,
}

/// `PUT /admin/secrets/{name}`'s body, for the OpenAPI document only: the
/// route reads the body itself.
#[derive(Deserialize, JsonSchema)]
#[schemars(rename = "SecretRequest")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the route reads the body itself"
)]
pub(crate) struct SecretRequest {
    /// A new key, saved encrypted at the apply exactly as typed (one line;
    /// the token trimmed of surrounding spaces and quotes); `"***"` keeps
    /// the current one.
    /// Write-only: never sent back. Send this or `variable`.
    #[schemars(schema_with = "crate::http::registry::operation::secret")]
    value: Option<String>,
    /// The name of an environment variable, written as `${NAME}`: refused
    /// unless the settings already hold that reference there.
    variable: Option<String>,
}

/// `GET /admin/secrets`' answer (E-1.14).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SecretList")]
pub(crate) struct ListAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    pub(super) revision: String,
    /// Every secret.
    pub(super) secrets: Vec<SecretView>,
}

/// A write's answer (E-1.6).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SecretStaged")]
pub(crate) struct StagedAnswer {
    /// Each staged file written.
    pub(super) staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    pub(super) revision: String,
    /// The secret as it will be once applied.
    pub(super) secret: SecretView,
}

/// A write's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "SecretResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the routes answer each kind themselves"
)]
pub(crate) enum SecretResult {
    /// Staged.
    Staged(StagedAnswer),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}
