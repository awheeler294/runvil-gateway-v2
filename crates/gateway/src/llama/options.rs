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
//! - the batch sizes, checkpoints and prompt cache (S-11.9, [`batch`]);
//! - how the model file is held in memory (S-11.10, [`memory`]), from
//!   `memory_mapping` and `[local] pin_in_memory` and `reserve_ram`
//!   ([`Hold`]);
//! - `--n-predict <n>` when `n_predict` is set and not -1 (S-11.25);
//! - the model's `chat_template` (S-11.18), as a file written in the chat
//!   templates folder when its model server starts and passed as
//!   `--chat-template-file <that file>` ([`LoadOptions::template`],
//!   [`super::server::template_file`]); else `--chat-template-file <the
//!   path as written>` when `chat_template_file` names a file, a leading
//!   `~` read as the home folder (S-11.19, D-143; blank and `builtin:`
//!   names pass nothing);
//! - the start-up defaults (S-11.11);
//! - `--embeddings` for an embedding model (S-15.33, [`Inputs::embedding`]);
//! - last, the model's `extra_args` as written, so they win (S-11.3),
//!   except the memory options S-11.10 takes out of them.
//!
//! Each of the Gateway's own options above is left out when `extra_args`
//! already set it ([`given`]): `-c` (S-11.4); every layer and `--fit`
//! option when they set layers, which then count as chosen by hand
//! (S-11.6; ruling 1 of PLAN-12.md); flash attention, and each memory
//! format (S-11.8, S-11.25), flash attention then being as `extra_args`
//! set it; `--metrics` and `--no-context-shift` (S-11.11); either
//! template (S-11.18, S-11.19); S-11.9's options and S-11.10's memory options, each
//! the same way. `--kv-unified` is never given (S-11.26).
//!
//! The environment (S-11.23), after the model server's key (S-1.7): the
//! memory variables S-11.10 removes from the inherited environment;
//! `CUDA_VISIBLE_DEVICES=-1` for an entry's 0 layers, so no NVIDIA card is
//! used, unless the model's `env` sets that variable (S-11.6; also when
//! `extra_args` set layers); then each entry of the model's `env`, which
//! replaces a variable of the same name, `LLAMA_API_KEY` included. The
//! Gateway puts no key of its own there and nothing of `env` on the
//! command line; the environment's values never show in debug output.

mod batch;
mod given;
mod memory;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::help::{self, Help, Listed};
use super::server::template_file::{Override, path_for};
use crate::settings::{GpuLayers, Hold, LocalModel, TemplateFile, template_path};
use given::Given;

/// A load's options and environment. Its debug output names the
/// environment's variables only, since a value of the model's `env` may be
/// a key (D-146).
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct LoadOptions {
    /// The options after the fixed start (S-1.7), in order.
    pub(crate) args: Vec<OsString>,
    /// Variables set in the model server's environment after its key
    /// (S-1.7).
    pub(crate) env: Vec<(OsString, OsString)>,
    /// Variables of the Gateway's own environment the model server does
    /// not inherit (S-11.10), removed before [`LoadOptions::env`] is set.
    pub(crate) removed_env: Vec<OsString>,
    /// The model's `extra_args` as given, also the last of
    /// [`LoadOptions::args`] (S-11.3), for S-13.35's rule.
    pub(crate) extra_args: Vec<String>,
    /// The model's `chat_template`, written and added to
    /// [`LoadOptions::args`] when its model server starts (S-11.18).
    pub(crate) template: Option<Override>,
}

impl fmt::Debug for LoadOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let env: Vec<(&OsString, &str)> = self.env.iter().map(|(name, _)| (name, "***")).collect();
        formatter
            .debug_struct("LoadOptions")
            .field("args", &self.args)
            .field("env", &env)
            .field("removed_env", &self.removed_env)
            .field("extra_args", &self.extra_args)
            .field(
                "template",
                &self.template.as_ref().map(|template| &template.path),
            )
            .finish()
    }
}

impl LoadOptions {
    /// Adds the option `name` and its `value`.
    fn pair(&mut self, name: &str, value: &dyn fmt::Display) {
        self.args.push(name.into());
        self.args.push(value.to_string().into());
    }

    /// Adds `--embeddings` after the Gateway's own options and before the
    /// model's `extra_args`, unless they hold `--embedding` or
    /// `--embeddings` (S-15.33).
    fn embedding_mode(&mut self) {
        self.mode("--embeddings", ["--embedding", "--embeddings"]);
    }

    /// Adds `--reranking` the same way, unless `extra_args` hold `--rerank`
    /// or `--reranking` (S-15.44).
    fn rerank_mode(&mut self) {
        self.mode("--reranking", ["--rerank", "--reranking"]);
    }

    /// Adds `option` after the Gateway's own options and before the model's
    /// `extra_args`, unless they hold one of `written`.
    fn mode(&mut self, option: &str, written: [&str; 2]) {
        if self.extra_args.iter().any(|arg| written.contains(&&**arg)) {
            return;
        }
        let at = self.args.len().saturating_sub(self.extra_args.len());
        self.args.insert(at, option.into());
        tracing::info!("starting in {} mode ({option})", &option[2..]);
    }

    /// Puts `--n-gpu-layers <layers> --fit off` among the Gateway's own
    /// options, before the model's `extra_args` (S-15.37), in place of the
    /// layer options the model's settings gave.
    fn fixed_layers(&mut self, layers: i64) {
        let own = self.args.len().saturating_sub(self.extra_args.len());
        let mut kept: Vec<OsString> = Vec::new();
        let mut skip = false;
        for arg in self.args.drain(..own) {
            if skip {
                skip = false;
            } else if arg == "--fit" || arg == "--n-gpu-layers" {
                skip = true;
            } else {
                kept.push(arg);
            }
        }
        kept.extend([
            "--n-gpu-layers".into(),
            layers.to_string().into(),
            "--fit".into(),
            "off".into(),
        ]);
        self.args.splice(0..0, kept);
    }

    /// Whether a model server started with these options and one started
    /// with `other` get the same command line and environment (S-11.3):
    /// the same options and `chat_template` (its text too, S-11.18), and
    /// the same variables set or removed, in whatever order.
    pub(crate) fn same_start(&self, other: &Self) -> bool {
        self.args == other.args
            && self.template == other.template
            && self.environment() == other.environment()
    }

    /// The variables these options set (`Some`) or remove (`None`).
    fn environment(&self) -> BTreeMap<&OsString, Option<&OsString>> {
        let mut variables = BTreeMap::new();
        for name in &self.removed_env {
            variables.insert(name, None);
        }
        for (name, value) in &self.env {
            variables.insert(name, Some(value));
        }
        variables
    }
}

/// What a load's options are worked out from besides the model's settings
/// ([`of`]), kept with a running model so the settings in effect later can
/// be compared by what they would give its model server (S-11.3, S-10.7).
#[derive(Debug, Clone, Default)]
pub(crate) struct Inputs {
    /// The build's help (S-11.13).
    pub(crate) help: Arc<Help>,
    /// `[local] pin_in_memory` and `reserve_ram` (S-11.10).
    pub(crate) hold: Hold,
    /// The saved-conversations folder (S-11.11).
    pub(crate) slots: Option<PathBuf>,
    /// The home folder (S-11.19).
    pub(crate) home: PathBuf,
    /// The chat templates folder (S-11.18).
    pub(crate) templates: PathBuf,
    /// Whether the model's file makes it an embedding model (S-9.16), which
    /// starts in embedding mode (S-15.33).
    pub(crate) embedding: bool,
    /// Whether its entry says `kind = "classifier"`, which starts it in
    /// rerank mode (S-15.44).
    pub(crate) rerank: bool,
    /// For the default embedding helper: its fixed `--n-gpu-layers`, with
    /// `--fit off` (S-15.37).
    pub(crate) helper_layers: Option<i64>,
}

impl Inputs {
    /// The options and environment a load of `model` gives.
    pub(crate) fn options(&self, model: &LocalModel) -> LoadOptions {
        let mut options = of(
            model,
            self.hold,
            &self.help,
            self.slots.as_deref(),
            (&self.home, &self.templates),
        );
        if self.embedding {
            options.embedding_mode();
        }
        if self.rerank {
            options.rerank_mode();
        }
        if let Some(layers) = self.helper_layers {
            options.fixed_layers(layers);
        }
        options
    }
}

/// The options and environment a load of `model`, its file held in memory
/// as `hold` says, gives a model server whose help is `help`, with the
/// saved-conversations folder `slots` (S-11.11, see
/// [`help::slots_folder`]), the home folder `home` (S-11.19) and the
/// chat templates folder `templates` (S-11.18).
pub(crate) fn of(
    model: &LocalModel,
    hold: Hold,
    help: &Help,
    slots: Option<&Path>,
    (home, templates): (&Path, &Path),
) -> LoadOptions {
    let in_memory = memory::held(&model.extra_args, hold, model.memory_mapping(), help);
    let given = Given(&in_memory.extra_args);
    let mut options = LoadOptions::default();
    if let Some(context) = model.context
        && !given.sets(given::CONTEXT)
    {
        options.pair("-c", &context);
    }
    if let Some(parallel) = model.parallel {
        options.pair("--parallel", &parallel);
    }
    if !given.sets(given::LAYERS) {
        layers(&mut options, model, help);
    }
    // The processor only (S-11.6): NVIDIA cards hidden, unless the model's
    // `env` sets the variable, even when `extra_args` set layers.
    if model.gpu_layers == GpuLayers::Layers(0) && !model.env.sets("CUDA_VISIBLE_DEVICES") {
        options
            .env
            .push(("CUDA_VISIBLE_DEVICES".into(), "-1".into()));
    }
    // Flash attention as `extra_args` set it, else the Gateway's own.
    let on = if let Some(on) = given.flash_attention() {
        on
    } else {
        let wanted = model.flash_attention();
        let flash_attention = help::flash_attention(help, wanted);
        let on = wanted && !flash_attention.is_empty();
        options.args.extend(flash_attention);
        on
    };
    options.args.extend(help::memory_formats(
        help,
        on,
        model
            .key_format()
            .filter(|_| !given.sets(given::KEY_FORMAT)),
        model
            .value_format()
            .filter(|_| !given.sets(given::VALUE_FORMAT)),
    ));
    batch::add(&mut options, model, help, given);
    options.args.extend(in_memory.args);
    if let Some(longest) = model.n_predict.filter(|longest| *longest != -1) {
        options.pair("--n-predict", &longest);
    }
    if let Some(text) = template_used(model) {
        options.template = Some(Override {
            path: path_for(templates, &model.name),
            text: text.to_owned(),
            at: options.args.len(),
        });
    } else if let TemplateFile::Path(path) = model.template_file()
        && !given.sets(given::TEMPLATE)
    {
        options.args.push("--chat-template-file".into());
        options.args.push(template_path(path, home).into());
    }
    let (metrics, context_shift) = (given.sets(given::METRICS), given.sets(given::CONTEXT_SHIFT));
    options.args.extend(
        help::start_up_defaults(help, slots)
            .into_iter()
            .filter(|arg| !(metrics && arg == "--metrics"))
            .filter(|arg| !(context_shift && arg == "--no-context-shift")),
    );
    options
        .args
        .extend(in_memory.extra_args.iter().map(OsString::from));
    options.extra_args = in_memory.extra_args;
    options.removed_env = in_memory.removed_env;
    options.env.extend(
        model
            .env
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value))),
    );
    options
}

/// The `chat_template` a load of `model` uses (S-11.18): none when blank,
/// or when `extra_args` name `--chat-template` or `--chat-template-file`
/// (those win). Only this one is checked before a load (S-11.21).
pub(crate) fn template_used(model: &LocalModel) -> Option<&str> {
    model
        .chat_template()
        .filter(|_| !Given(&model.extra_args).sets(given::TEMPLATE))
}

/// S-11.6's layer options for `model`.
fn layers(options: &mut LoadOptions, model: &LocalModel, help: &Help) {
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
        }
    }
}

#[cfg(test)]
#[path = "options-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "options/extra-tests.rs"]
mod extra_tests;

#[cfg(test)]
#[path = "options/common-tests.rs"]
mod common_tests;

#[cfg(test)]
#[path = "options/batch-tests.rs"]
mod batch_tests;

#[cfg(test)]
#[path = "options/memory-tests.rs"]
mod memory_tests;

#[cfg(test)]
#[path = "options/embedding-tests.rs"]
mod embedding_tests;

#[cfg(test)]
#[path = "options/rerank-tests.rs"]
mod rerank_tests;
