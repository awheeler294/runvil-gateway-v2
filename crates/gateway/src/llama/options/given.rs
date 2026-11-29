//! What a model's `extra_args` already set (S-11.3): each option the
//! Gateway adds for a setting is left out when they set it, as each entry
//! of section 11 says. Options are read as S-11.15 reads them
//! ([`crate::llama::extra_args::last_use`]): the name before any `=`, `_`
//! read as `-` in `--` names.

use crate::llama::extra_args::last_use;

/// The context (S-11.4).
pub(super) const CONTEXT: &[&str] = &["-c", "--ctx-size"];

/// The layers: options that count as layers chosen by hand (S-11.6; ruling
/// 1 of PLAN-12.md).
pub(super) const LAYERS: &[&str] = &["-ngl", "--gpu-layers", "--n-gpu-layers", "--fit", "-fit"];

/// Flash attention (S-11.8, S-11.25).
const FLASH_ATTENTION: &[&str] = &["-fa", "--flash-attn"];

/// The memory format of the conversation memory's keys (S-11.8).
pub(super) const KEY_FORMAT: &[&str] = &["-ctk", "--cache-type-k"];

/// The memory format of its values (S-11.8).
pub(super) const VALUE_FORMAT: &[&str] = &["-ctv", "--cache-type-v"];

/// The statistics (S-11.11).
pub(super) const METRICS: &[&str] = &["--metrics", "--no-metrics"];

/// Context shift (S-11.11).
pub(super) const CONTEXT_SHIFT: &[&str] = &["--context-shift", "--no-context-shift"];

/// A chat template (S-11.18, S-11.19).
pub(super) const TEMPLATE: &[&str] = &["--chat-template", "--chat-template-file"];

/// The request slots (S-11.5, S-11.15's names).
pub(super) const SLOTS: &[&str] = &["-np", "--parallel", "--n-parallel"];

/// The batch size (S-11.9): only the name the spec gives.
pub(super) const BATCH: &[&str] = &["--batch-size"];

/// The micro-batch size (S-11.9; S-12's estimate names `-ub` too).
pub(super) const MICRO_BATCH: &[&str] = &["-ub", "--ubatch-size"];

/// The conversation checkpoints, under either name (S-11.9).
pub(super) const CHECKPOINTS: &[&str] = &["--ctx-checkpoints", "--swa-checkpoints"];

/// The prompt cache (S-11.9).
pub(super) const CACHE_RAM: &[&str] = &["--cache-ram"];

/// A model's `extra_args`, as far as the Gateway's own options look at
/// them.
#[derive(Clone, Copy)]
pub(super) struct Given<'a>(pub(super) &'a [String]);

impl Given<'_> {
    /// Whether they set any of the options `names`.
    pub(super) fn sets(self, names: &[&str]) -> bool {
        last_use(self.0, names).is_some()
    }

    /// Whether they turn flash attention on (`Some(true)`) or off
    /// (`Some(false)`), by the last `-fa` or `--flash-attn`: off when its
    /// value is `off`, `disabled`, `false` or `0` (any letter case,
    /// surrounding spaces removed), else on (a bare option, as an older
    /// build reads it, and `auto` included); `None` when they set neither.
    pub(super) fn flash_attention(self) -> Option<bool> {
        let values = last_use(self.0, FLASH_ATTENTION)?;
        let off = values.first().is_some_and(|value| {
            let value = value.trim().to_ascii_lowercase();
            matches!(value.as_str(), "off" | "disabled" | "false" | "0")
        });
        Some(!off)
    }

    /// The request slots they set, by the last `-np`, `--parallel` or
    /// `--n-parallel`: its value when a whole number from 1, else (`-1`,
    /// for one) the model server's own number `own`; `None` when they set
    /// none.
    pub(super) fn slots(self, own: u32) -> Option<u32> {
        let values = last_use(self.0, SLOTS)?;
        Some(
            values
                .first()
                .and_then(|value| value.trim().parse::<u32>().ok())
                .filter(|slots| *slots >= 1)
                .unwrap_or(own),
        )
    }
}
