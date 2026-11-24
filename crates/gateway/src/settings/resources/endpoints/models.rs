//! The `[[model]]` entries a connect adds (S-16.27, S-16.32): the item's
//! keys, then the cloud model sheet's, then the defaults. Split from
//! `endpoints.rs` to keep it under 500 lines.

use serde_json::{Map, Value, json};

use super::{ModelItem, text};
use crate::download::sheet::types::{ModelEntry, ModelKind};

/// A new `[[model]]` named `name` for the item `item` on the connection
/// `id`: the item's keys, then the sheet's `entry` (S-16.32), then
/// `kind = "chat"`, `description = ""` and, for a chat model,
/// `thinking = "never"`.
///
/// # Errors
///
/// No `context` from the item or the sheet (S-16.27).
pub(super) fn filled(
    name: &str,
    item: &ModelItem,
    entry: Option<&ModelEntry>,
    id: &str,
) -> Result<Map<String, Value>, String> {
    let mut model = Map::new();
    model.insert("name".to_owned(), Value::String(name.to_owned()));
    model.insert("upstream".to_owned(), Value::String(item.upstream.clone()));
    model.insert("endpoints".to_owned(), json!([id]));
    let sheet = entry.map_or_default(from_sheet);
    for (key, value) in item.keys.iter().chain(sheet.iter()) {
        model.entry(key.clone()).or_insert_with(|| value.clone());
    }
    model
        .entry("kind")
        .or_insert_with(|| Value::String("chat".to_owned()));
    model
        .entry("description")
        .or_insert_with(|| Value::String(String::new()));
    if text(&model, "kind") == Some("chat") {
        model
            .entry("thinking")
            .or_insert_with(|| Value::String("never".to_owned()));
    }
    if model.get("context").is_none_or(Value::is_null) {
        return Err(format!(
            "`{name}`: context is required (the cloud model sheet gives none for this model)"
        ));
    }
    Ok(model)
}

/// The `[[model]]` keys the sheet's `entry` gives (S-16.32). The effort
/// fields only for a model that can think, so a model that cannot is
/// never refused for them (S-16.2).
fn from_sheet(entry: &ModelEntry) -> Map<String, Value> {
    let mut model = Map::new();
    let kind = match entry.kind {
        ModelKind::Chat => "chat",
        ModelKind::Embedding => "embedding",
        ModelKind::Classifier => "classifier",
        ModelKind::Speech => "speech",
        ModelKind::Transcription => "transcription",
        ModelKind::Image => "image",
        ModelKind::Video => "video",
    };
    model.insert("kind".to_owned(), json!(kind));
    model.insert("description".to_owned(), json!(entry.display_name));
    if let Some(context) = entry.context_window {
        model.insert("context".to_owned(), json!(context));
    }
    let thinking = if !entry.thinking.supported {
        "never"
    } else if entry.thinking.enabled {
        "switchable"
    } else {
        "always"
    };
    if kind == "chat" {
        model.insert("thinking".to_owned(), json!(thinking));
    }
    model.insert("images".to_owned(), json!(entry.images));
    if let Some(most) = entry.max_output {
        model.insert("max_output".to_owned(), json!(most));
    }
    if kind == "chat" && thinking != "never" {
        model.insert(
            "adaptive_thinking".to_owned(),
            json!(entry.thinking.adaptive),
        );
        if !entry.effort_levels.is_empty() {
            model.insert("effort_levels".to_owned(), json!(entry.effort_levels));
            if let Some(effort) = &entry.default_effort {
                model.insert("default_effort".to_owned(), json!(effort));
            }
        }
    }
    model
}
