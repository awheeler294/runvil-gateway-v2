//! What the endpoint routes answer (S-16.26 to S-16.28): the connections
//! in effect and as they will be once applied, keys only as `status` and
//! `hint` (S-2.12), and the answers' shapes for the OpenAPI document.
//! Split from `routes.rs` to keep it under 500 lines.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::keys;
use crate::settings::Settings;
use crate::settings::stage::dry_run::DryRunAnswer;
use crate::settings::view::secrets::Status;

/// `POST /admin/endpoints/{id}`'s body (S-16.27), for the OpenAPI
/// document only: the route reads the body itself.
#[derive(serde::Deserialize, JsonSchema)]
#[schemars(rename = "EndpointConnect")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the route reads the body itself"
)]
pub(crate) struct ConnectBody {
    /// A new key, saved encrypted; left out to keep the current one.
    /// Marked `writeOnly` (E-2.1): the Gateway never sends it back.
    #[schemars(extend("writeOnly" = true))]
    pub(super) api_key: Option<String>,
    /// The connection's address; left out for a listed provider or to keep
    /// the current one.
    pub(super) base_url: Option<String>,
    /// Models to add: the provider's name for each (text), or an object with
    /// `upstream` and any other `[[model]]` keys.
    pub(super) models: Option<Vec<Value>>,
}

/// One online model of a connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "EndpointModel")]
pub(crate) struct ModelView {
    /// Its public name.
    pub(super) name: String,
    /// The provider's name for it.
    pub(super) upstream: String,
}

/// One connection (S-16.26), its key only as `status` and `hint`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "Endpoint")]
pub(crate) struct EndpointView {
    /// `id`.
    pub(super) id: String,
    /// `openai`, `anthropic` or `gemini`.
    pub(super) protocol: String,
    /// The address, without a trailing `/`.
    pub(super) base_url: String,
    /// The key's state.
    pub(super) status: Status,
    /// The key's hint (`sk-…6789`), or null.
    pub(super) hint: Option<String>,
    /// The online models it serves.
    pub(super) models: Vec<ModelView>,
}

/// `GET /admin/endpoints`' answer (S-16.26, E-1.1).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "EndpointList")]
pub(crate) struct ListAnswer {
    /// The settings' revision (E-1.1), also in `ETag`.
    pub(super) revision: String,
    /// The built-in list of providers, `id` to `protocol` (S-16.25).
    pub(super) supported: BTreeMap<String, String>,
    /// The connections in effect, by `id`.
    pub(super) endpoints: Vec<EndpointView>,
}

/// A connect's answer (S-16.27).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "EndpointStaged")]
pub(crate) struct ConnectAnswer {
    /// Each staged file written.
    pub(super) staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    pub(super) revision: String,
    /// The connection as it will be once applied.
    pub(super) endpoint: EndpointView,
}

/// A disconnect's answer (S-16.28).
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "EndpointRemoved")]
pub(crate) struct DisconnectAnswer {
    /// Each staged file written.
    pub(super) staged: Vec<String>,
    /// The settings' revision after the write (E-1.1).
    pub(super) revision: String,
    /// What the removal takes away.
    pub(super) removed: RemovedView,
}

/// What a disconnect removes.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "EndpointRemovedItems")]
pub(crate) struct RemovedView {
    /// The connection's `id`.
    pub(super) endpoint: String,
    /// The models only it served.
    pub(super) models: Vec<String>,
    /// The aliases naming a removed model.
    pub(super) aliases: Vec<String>,
}

/// A connect's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "EndpointConnectResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the route answers each kind itself"
)]
pub(crate) enum ConnectResult {
    /// Staged.
    Staged(ConnectAnswer),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}

/// A disconnect's answers, for the OpenAPI document only.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "EndpointDisconnectResult")]
#[expect(
    dead_code,
    reason = "only described in the OpenAPI document; the route answers each kind itself"
)]
pub(crate) enum DisconnectResult {
    /// Staged.
    Staged(DisconnectAnswer),
    /// A dry run: nothing is staged.
    DryRun(DryRunAnswer),
}

/// The environment, for `${NAME}` keys.
pub(super) fn var(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// The protocol's name in the settings.
pub(super) const fn protocol_name(protocol: crate::settings::online::Protocol) -> &'static str {
    match protocol {
        crate::settings::online::Protocol::OpenAi => "openai",
        crate::settings::online::Protocol::Anthropic => "anthropic",
        crate::settings::online::Protocol::Gemini => "gemini",
    }
}

/// The connections in effect in `settings`, by `id` (S-16.26): each with
/// the models it serves (its first-named connection; decision 446).
pub(super) fn in_effect(settings: &Settings) -> Vec<EndpointView> {
    let mut endpoints: Vec<EndpointView> = settings
        .online
        .endpoints
        .iter()
        .map(|endpoint| {
            let (status, hint) = keys::of(
                settings.written.table(),
                &settings.saved,
                &endpoint.id,
                &var,
            );
            EndpointView {
                id: endpoint.id.clone(),
                protocol: protocol_name(endpoint.protocol).to_owned(),
                base_url: endpoint.base_url.clone(),
                status,
                hint,
                models: settings
                    .online
                    .models
                    .iter()
                    .filter(|model| model.endpoint == endpoint.id)
                    .map(|model| ModelView {
                        name: model.name.clone(),
                        upstream: model.upstream.clone(),
                    })
                    .collect(),
            }
        })
        .collect();
    endpoints.sort_by(|a, b| a.id.cmp(&b.id));
    endpoints
}

/// The connection `id` in the settings `doc` as `GET /admin/config` shows
/// them, as it will be once applied, its key `key`.
pub(super) fn staged_view(
    doc: &Map<String, Value>,
    id: &str,
    key: (Status, Option<String>),
) -> EndpointView {
    let text = |object: &Map<String, Value>, name: &str| {
        object.get(name).and_then(Value::as_str).map(str::to_owned)
    };
    let objects = |name: &str| {
        doc.get(name)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .cloned()
            .collect::<Vec<_>>()
    };
    let entry = objects("endpoint")
        .into_iter()
        .find(|entry| text(entry, "id").as_deref() == Some(id))
        .unwrap_or_default();
    let models = objects("model")
        .into_iter()
        .filter(|model| {
            let first = model
                .get("endpoints")
                .and_then(Value::as_array)
                .and_then(|list| list.first());
            first.and_then(Value::as_str) == Some(id)
                && text(model, "kind").as_deref() != Some("speech")
        })
        .map(|model| {
            let name = text(&model, "name").unwrap_or_default();
            ModelView {
                upstream: text(&model, "upstream").unwrap_or_else(|| name.clone()),
                name,
            }
        })
        .collect();
    EndpointView {
        id: id.to_owned(),
        protocol: text(&entry, "protocol").unwrap_or_else(|| "openai".to_owned()),
        base_url: text(&entry, "base_url")
            .unwrap_or_default()
            .trim()
            .trim_end_matches('/')
            .to_owned(),
        status: key.0,
        hint: key.1,
        models,
    }
}
