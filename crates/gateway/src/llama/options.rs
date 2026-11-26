//! A load's own options and environment for its model server (S-11.3),
//! from the model's `[[local_model]]` entry and the build's help
//! ([`super::help`], S-11.13), in this order after the fixed start of
//! S-1.7:
//!
//! - `-c <context>` when `context` is set (S-11.4);
//! - `--parallel <n>` when `parallel` is set (S-11.5);
//! - the layers (S-11.6): `--fit on`, llama.cpp's own fitting, for
//!   `"auto"`, left out, and -1 (S-10.29; the MVP makes no fitting plan,
//!   S-12, OVERNIGHT-DECISIONS.md 332); `--n-gpu-layers <n> --fit off` for
//!   layers chosen by hand; `--fit` only when the build's help lists it or
//!   could not be read (S-11.3, S-11.13, as for S-11.8's options);
//! - flash attention (S-11.8, S-11.25): `on`, or `off` for
//!   `flash_attention = false`, as the build takes it;
//! - the memory formats (S-11.8), a quantized value format given as `f16`
//!   when flash attention is off;
//! - `--n-predict <n>` when `n_predict` is set and not -1 (S-11.25);
//! - `--chat-template-file <the path as written>` when `chat_template_file`
//!   names a file, a leading `~` read as the home folder (S-11.19, D-143;
//!   blank and `builtin:` names pass nothing; `chat_template` and
//!   `extra_args` are not read yet);
//! - the start-up defaults (S-11.11).
//!
//! The environment: `CUDA_VISIBLE_DEVICES=-1` for 0 layers, so no NVIDIA
//! card is used (S-11.6). The model's `extra_args` and `env` are not read
//! yet.

use std::ffi::OsString;
use std::path::Path;

use super::help::{self, Help, Listed};
use crate::settings::{GpuLayers, LocalModel, TemplateFile, template_path};

/// A load's options and environment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LoadOptions {
    /// The options after the fixed start (S-1.7), in order.
    pub(crate) args: Vec<OsString>,
    /// Variables set in the model server's environment after its key
    /// (S-1.7).
    pub(crate) env: Vec<(OsString, OsString)>,
}

impl LoadOptions {
    /// Adds the option `name` and its `value`.
    fn pair(&mut self, name: &str, value: &dyn std::fmt::Display) {
        self.args.push(name.into());
        self.args.push(value.to_string().into());
    }
}

/// The options and environment a load of `model` gives a model server
/// whose help is `help`, with the saved-conversations folder `slots`
/// (S-11.11, see [`help::slots_folder`]) and the home folder `home`
/// (S-11.19).
pub(crate) fn of(
    model: &LocalModel,
    help: &Help,
    slots: Option<&Path>,
    home: &Path,
) -> LoadOptions {
    let mut options = LoadOptions::default();
    if let Some(context) = model.context {
        options.pair("-c", &context);
    }
    if let Some(parallel) = model.parallel {
        options.pair("--parallel", &parallel);
    }
    // `--fit` depends on the build (S-11.3): given when its help lists it
    // or could not be read, as for S-11.8's options (S-11.13).
    let fit = !matches!(help.option("--fit"), Listed::No);
    match model.gpu_layers {
        GpuLayers::Auto | GpuLayers::LlamaCpp => {
            if fit {
                options.pair("--fit", &"on");
            }
        }
        GpuLayers::Layers(layers) => {
            options.pair("--n-gpu-layers", &layers);
            if fit {
                options.pair("--fit", &"off");
            }
            if layers == 0 {
                options
                    .env
                    .push(("CUDA_VISIBLE_DEVICES".into(), "-1".into()));
            }
        }
    }
    let wanted = model.flash_attention();
    let flash_attention = help::flash_attention(help, wanted);
    let on = wanted && !flash_attention.is_empty();
    options.args.extend(flash_attention);
    options.args.extend(help::memory_formats(
        help,
        on,
        model.key_format(),
        model.value_format(),
    ));
    if let Some(longest) = model.n_predict.filter(|longest| *longest != -1) {
        options.pair("--n-predict", &longest);
    }
    if let TemplateFile::Path(path) = model.template_file() {
        options.args.push("--chat-template-file".into());
        options.args.push(template_path(path, home).into());
    }
    options.args.extend(help::start_up_defaults(help, slots));
    options
}

#[cfg(test)]
#[path = "options-tests.rs"]
mod tests;
