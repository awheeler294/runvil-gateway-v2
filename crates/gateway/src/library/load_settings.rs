//! `load_settings` in a local model's details (S-9.17): what it would load
//! with now, its entry (or the entry a model found on disk loads with)
//! with what its last load route calls asked for and keep (S-10.6,
//! S-11.7). Its environment is never shown (D-146); `gpus` and
//! `tensor_split` are `null` until section 12's cards are built.

use schemars::JsonSchema;
use serde::Serialize;

use crate::settings::{GpuLayers, LocalModel};

/// What a model would load with now (S-9.17).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub(crate) struct LoadSettings {
    /// The context size in tokens; null when the Gateway picks it.
    pub(super) context: Option<u64>,
    /// Layers on the graphics card: "auto" to let the Gateway fit them, -1
    /// to leave them to llama.cpp, or a whole number.
    gpu_layers: ShownLayers,
    /// Requests answered at once; null for the model server's own number.
    parallel: Option<u32>,
    /// Extra model server options, as written.
    extra_args: Vec<String>,
    /// The graphics cards; null in this version.
    gpus: Option<Vec<u32>>,
    /// How the model is split across the cards; null in this version.
    tensor_split: Option<Vec<f64>>,
}

/// `gpu_layers` as the settings write it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
enum ShownLayers {
    /// -1, or a whole number of layers from 0 up.
    Number(i64),
    /// "auto".
    Text(String),
}

impl LoadSettings {
    /// The settings `model`, the settings in effect, gives.
    pub(crate) fn of(model: &LocalModel) -> Self {
        Self {
            context: model.context.map(u64::from),
            gpu_layers: match model.gpu_layers {
                GpuLayers::Auto => ShownLayers::Text("auto".to_owned()),
                GpuLayers::LlamaCpp => ShownLayers::Number(-1),
                GpuLayers::Layers(layers) => ShownLayers::Number(i64::from(layers)),
            },
            parallel: model.parallel,
            extra_args: model.extra_args.clone(),
            gpus: None,
            tensor_split: None,
        }
    }
}

#[cfg(test)]
#[path = "load_settings-tests.rs"]
mod tests;
