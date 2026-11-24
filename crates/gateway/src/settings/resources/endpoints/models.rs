//! The `[[model]]` entries a connect adds (S-16.27, S-16.32): the item's
//! keys, then the cloud model sheet's, then the defaults. Split from
//! `endpoints.rs` to keep it under 500 lines.

use serde_json::{Map, Value, json};

use super::{ModelItem, text};
use crate::download::sheet::types::{ModelEntry, ModelKind};

/// A new `[[model]]` named `name` for the item `item` on the connection
/// `id`: the item's keys first; then each key the item leaves out from
/// the sheet's `entry` (S-16.32) where it fits what the item gave
/// (decision 448): the thinking and effort fields only on a chat model
/// that can think, `default_effort` only with the sheet's own
/// `effort_levels`, `max_output` only within the context; then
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
    for (key, value) in &item.keys {
        model.entry(key.clone()).or_insert_with(|| value.clone());
    }
    let sheet = entry.map_or_default(from_sheet);
    let fill = |model: &mut Map<String, Value>, key: &str| {
        if let Some(value) = sheet.get(key) {
            model.entry(key.to_owned()).or_insert_with(|| value.clone());
        }
    };
    for key in ["kind", "description", "context", "images"] {
        fill(&mut model, key);
    }
    let kind = text(&model, "kind").unwrap_or("chat").to_owned();
    if kind == "chat" {
        fill(&mut model, "thinking");
    }
    let thinking = text(&model, "thinking").unwrap_or("never").to_owned();
    if kind == "chat" && thinking != "never" {
        fill(&mut model, "adaptive_thinking");
        if !model.contains_key("effort_levels") {
            fill(&mut model, "effort_levels");
            fill(&mut model, "default_effort");
        }
    }
    let context = model.get("context").and_then(Value::as_u64);
    let most = sheet.get("max_output").and_then(Value::as_u64);
    if most.is_some_and(|most| context.is_none_or(|context| most <= context)) {
        fill(&mut model, "max_output");
    }
    model
        .entry("kind")
        .or_insert_with(|| Value::String("chat".to_owned()));
    model
        .entry("description")
        .or_insert_with(|| Value::String(String::new()));
    if kind == "chat" {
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

/// Every `[[model]]` key the sheet's `entry` gives (S-16.32); [`filled`]
/// takes those that fit.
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
    model.insert("thinking".to_owned(), json!(thinking));
    model.insert("images".to_owned(), json!(entry.images));
    if let Some(most) = entry.max_output {
        model.insert("max_output".to_owned(), json!(most));
    }
    if entry.thinking.supported {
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
