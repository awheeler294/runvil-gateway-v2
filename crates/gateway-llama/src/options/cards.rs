//! Graphics card options and environment (S-12.14 to S-12.16).

use super::LoadOptions;
use super::ModelArgsSpec;
use gateway_platform::Card;
use std::ffi::OsString;

/// Adds the card choice's environment variables (S-12.15, S-12.16). The
/// model's own `env` is added later and replaces any of the same name
/// (S-11.23).
pub(super) fn environment(options: &mut LoadOptions, model: &ModelArgsSpec<'_>, backend: &str) {
    if !model.gpus.is_empty() {
        let listed = model
            .gpus
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        match backend {
            "cuda" => set(options, "CUDA_VISIBLE_DEVICES", &listed),
            "rocm" => {
                set(options, "CUDA_VISIBLE_DEVICES", &listed);
                set(options, "HIP_VISIBLE_DEVICES", &listed);
            }
            _ => {}
        }
    }
    // On a CUDA build the numbering of the chosen numbers must match
    // nvidia-smi's (S-12.16).
    if backend == "cuda" && (model.gpus.len() >= 2 || model.tensor_split.is_some()) {
        set(options, "CUDA_DEVICE_ORDER", "PCI_BUS_ID");
    }
}

/// Adds the card choice's options, after the Gateway's own and before
/// `extra_args` (S-12.14, S-12.16).
pub(super) fn arguments(
    options: &mut LoadOptions,
    model: &ModelArgsSpec<'_>,
    backend: &str,
    cards: &[Card],
) {
    if !model.gpus.is_empty() {
        let devices = match backend {
            "vulkan" => Some(
                model
                    .gpus
                    .iter()
                    .map(|number| format!("Vulkan{number}"))
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            "sycl" | "cpu" | "unknown" => Some(
                model
                    .gpus
                    .iter()
                    .map(|number| {
                        cards
                            .iter()
                            .find(|card| i64::from(card.index) == *number)
                            .map_or_else(|| number.to_string(), |card| card.device.clone())
                    })
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            _ => None,
        };
        if let Some(devices) = devices {
            options.args.push("--device".into());
            options.args.push(OsString::from(devices));
        }
    }
    if model.gpus.len() >= 2 || model.tensor_split.is_some() {
        options.args.push("--split-mode".into());
        options.args.push("layer".into());
    }
    if let Some(shares) = model.tensor_split {
        let listed = shares
            .iter()
            .map(|share| shortest(*share))
            .collect::<Vec<_>>()
            .join(",");
        options.args.push("--tensor-split".into());
        options.args.push(OsString::from(listed));
    }
}

fn set(options: &mut LoadOptions, name: &str, value: &str) {
    options
        .env
        .push((OsString::from(name), OsString::from(value)));
}

/// A share written shortest: `3`, `1.5`, `0.25` (S-12.16).
fn shortest(share: f64) -> String {
    let share = if share == 0.0 { 0.0 } else { share };
    share.to_string()
}
