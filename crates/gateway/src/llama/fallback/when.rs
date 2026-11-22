//! When a load may fall back to the processor (S-13.35), and what counts
//! as a hard crash (S-13.37).

use std::ffi::OsString;

use crate::llama::record::Record;

/// llama.cpp's options that place a model by hand (S-13.35).
const OPTIONS: [&str; 31] = [
    "-sm",
    "--split-mode",
    "-ts",
    "--tensor-split",
    "-ngl",
    "--gpu-layers",
    "--n-gpu-layers",
    "-fit",
    "--fit",
    "-ncmoe",
    "--n-cpu-moe",
    "-cmoe",
    "--cpu-moe",
    "--device",
    "-dev",
    "--main-gpu",
    "-mg",
    "-ot",
    "--override-tensor",
    "-otd",
    "--override-tensor-draft",
    "--spec-draft-override-tensor",
    "--spec-draft-device",
    "-devd",
    "--device-draft",
    "--spec-draft-ngl",
    "-ngld",
    "--gpu-layers-draft",
    "--n-gpu-layers-draft",
    "--mmproj-offload",
    "--no-mmproj-offload",
];

/// llama.cpp's variables that place a model by hand (S-13.35).
const VARIABLES: [&str; 14] = [
    "LLAMA_ARG_CPU_MOE",
    "LLAMA_ARG_N_CPU_MOE",
    "LLAMA_ARG_N_GPU_LAYERS",
    "LLAMA_ARG_TENSOR_SPLIT",
    "LLAMA_ARG_FIT",
    "LLAMA_ARG_FIT_TARGET",
    "LLAMA_ARG_FIT_CTX",
    "LLAMA_ARG_DEVICE",
    "LLAMA_ARG_MAIN_GPU",
    "LLAMA_ARG_SPLIT_MODE",
    "LLAMA_ARG_OVERRIDE_TENSOR",
    "LLAMA_ARG_N_GPU_LAYERS_DRAFT",
    "LLAMA_ARG_MMPROJ_OFFLOAD",
    "GGML_BACKEND_PATH",
];

/// A load's placement settings (S-11, S-12) and the model server's
/// environment. Of the settings, only `gpu_layers` exists yet
/// ([`Placement::of_load`]).
pub(crate) struct Placement<'a> {
    /// `gpu_layers`, when set.
    pub(crate) gpu_layers: Option<i64>,
    /// How many cards `gpus` lists.
    pub(crate) gpus: usize,
    /// Whether `tensor_split` is set.
    pub(crate) tensor_split: bool,
    /// `n_cpu_moe`, when set.
    pub(crate) n_cpu_moe: Option<u32>,
    /// `extra_args`.
    pub(crate) extra_args: &'a [String],
    /// The model server's environment: the model's `env`, else the
    /// Gateway's.
    pub(crate) env: &'a dyn Fn(&str) -> Option<OsString>,
}

/// The Gateway's own environment.
fn gateway_env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

impl Placement<'static> {
    /// A load of this version: its entry's `gpu_layers` (`None` for
    /// `"auto"`), no other placement settings, and the Gateway's
    /// environment.
    pub(crate) fn of_load(gpu_layers: Option<i64>) -> Self {
        Self {
            gpu_layers,
            gpus: 0,
            tensor_split: false,
            n_cpu_moe: None,
            extra_args: &[],
            env: &gateway_env,
        }
    }
}

/// Whether `record` counts as automatic (S-13.19, S-13.20): its choice is
/// `auto` or marked unavailable, or an old record has none.
pub(crate) fn automatic(record: &Record) -> bool {
    record.backend_choice_unavailable
        || record
            .backend_choice
            .as_deref()
            .is_none_or(|choice| choice == "auto")
}

/// Whether `placement` is automatic (S-13.35): no `gpu_layers`, no cards,
/// no `tensor_split`, `n_cpu_moe` 0 or unset, none of llama.cpp's
/// placement options in `extra_args` (also `--flag=value`, `_` read as
/// `-`), and none of its placement variables set and not empty.
pub(crate) fn automatic_placement(placement: &Placement<'_>) -> bool {
    placement.gpu_layers.is_none()
        && placement.gpus == 0
        && !placement.tensor_split
        && placement.n_cpu_moe.is_none_or(|n| n == 0)
        && !placement.extra_args.iter().any(|arg| places_by_hand(arg))
        && !VARIABLES
            .iter()
            .any(|name| (placement.env)(name).is_some_and(|value| !value.is_empty()))
}

/// Whether the word `arg` is one of llama.cpp's placement options.
fn places_by_hand(arg: &str) -> bool {
    if !arg.starts_with('-') {
        return false;
    }
    let option = arg.split_once('=').map_or(arg, |(option, _)| option);
    let option = option.replace('_', "-");
    OPTIONS.contains(&option.as_str())
}

/// Whether an exit with `code`, or killed by `signal`, is a hard crash
/// (S-13.37): on Windows an exit code of 0xC0000000 or above (an access
/// violation and the like) or 3 (a failed assert); elsewhere killed by
/// SIGILL, SIGABRT, SIGBUS, SIGFPE or SIGSEGV. A kill, a stop or an
/// ordinary error exit is not.
pub(crate) fn hard_crash(code: Option<i32>, signal: Option<i32>) -> bool {
    if cfg!(windows) {
        return code.is_some_and(|code| {
            let code = u32::from_ne_bytes(code.to_ne_bytes());
            code >= 0xC000_0000 || code == 3
        });
    }
    // SIGILL, SIGABRT, SIGFPE, SIGSEGV, and SIGBUS (7 on Linux, 10 on
    // macOS and the BSDs).
    let bus = if cfg!(target_os = "linux") { 7 } else { 10 };
    signal.is_some_and(|signal| [4, 6, 8, 11, bus].contains(&signal))
}

#[cfg(test)]
#[path = "when-tests.rs"]
mod tests;
