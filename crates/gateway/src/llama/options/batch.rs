//! Batch sizes, checkpoints and the prompt cache (S-11.9), each left out
//! when the model's `extra_args` already set it (S-11.3, as for the
//! Gateway's other options; only the names the spec gives are looked for):
//!
//! - `n_batch`: `--batch-size <the largest of n_batch, 2 and the model's
//!   request slots>`, since the model server stops below 2 or below its
//!   slots. The slots are the ones the model server takes: those
//!   `extra_args` set with `-np`, `--parallel` or `--n-parallel` (their
//!   last use counts, S-11.3), else `parallel`, else the model server's own
//!   number ([`help::default_parallel_slots`], S-11.14; ruling 4 of
//!   PLAN-12.md), which a value in `extra_args` other than a whole number
//!   from 1 also leaves it with;
//! - `n_ubatch`: `--ubatch-size <n>`;
//! - `ctx_checkpoints`: `--ctx-checkpoints <n>`, or `--swa-checkpoints <n>`
//!   on a build that has only that older name; left out, with an
//!   information line in the log, on a build that has neither;
//! - `cache_ram`: `--cache-ram <n>` when the build has the option; else
//!   left out with an information line.
//!
//! A help that could not be read counts as listing each option (S-11.13).

use super::LoadOptions;
use super::given::{self, Given};
use crate::llama::help::{self, Help, Listed};
use crate::settings::LocalModel;

/// Adds S-11.9's options of `model` to `options`, with the build's help
/// `help` and what its `extra_args` set, `given`.
pub(super) fn add(options: &mut LoadOptions, model: &LocalModel, help: &Help, given: Given<'_>) {
    let name = &model.name;
    if let Some(batch) = model.n_batch
        && !given.sets(given::BATCH)
    {
        let own = help::default_parallel_slots(help);
        let slots = given.slots(own).or(model.parallel).unwrap_or(own);
        options.pair("--batch-size", &batch.max(2).max(slots));
    }
    if let Some(micro) = model.n_ubatch
        && !given.sets(given::MICRO_BATCH)
    {
        options.pair("--ubatch-size", &micro);
    }
    if let Some(checkpoints) = model.ctx_checkpoints
        && !given.sets(given::CHECKPOINTS)
    {
        match (
            help.option("--ctx-checkpoints"),
            help.lists("--swa-checkpoints"),
        ) {
            (Listed::Unknown | Listed::Yes { .. }, _) => {
                options.pair("--ctx-checkpoints", &checkpoints);
            }
            (Listed::No, true) => options.pair("--swa-checkpoints", &checkpoints),
            (Listed::No, false) => tracing::info!(
                "model \"{name}\": ctx_checkpoints is not passed: this llama-server has neither --ctx-checkpoints nor --swa-checkpoints"
            ),
        }
    }
    if let Some(cache) = model.cache_ram
        && !given.sets(given::CACHE_RAM)
    {
        if matches!(help.option("--cache-ram"), Listed::No) {
            tracing::info!(
                "model \"{name}\": cache_ram is not passed: this llama-server has no --cache-ram"
            );
        } else {
            options.pair("--cache-ram", &cache);
        }
    }
}
