//! Out-of-memory detection and retry steps for a load (S-12.38).
//!
//! The vendor word lists and step order come only from Studio and are
//! flagged for the later legal check (LEGAL-LIST.md, item 11).

/// At most this many retries, four starts in all (S-12.38).
pub const MAX_RETRIES: usize = 3;

/// Words from the first of S-12.38's two lists, matched inside a lower-cased
/// output line.
const OUT_OF_MEMORY: [&str; 5] = [
    "out of memory",
    "failed to allocate",
    "cudamalloc failed",
    "hiperroroutofmemory",
    "vk_error_out_of_device_memory",
];

/// Words from the second list: the vendor or device a memory error names.
const VENDOR: [&str; 13] = [
    "cuda",
    "hiperror",
    "hipmalloc",
    "ggml_backend_hip",
    "rocm",
    "vulkan",
    "vk_",
    "metal",
    "sycl",
    "oneapi",
    "musa",
    "gpu",
    "device memory",
];

/// Whether a failed start's last output lines show it ran out of graphics
/// memory: one line, lower-cased, holds a word from each of S-12.38's two
/// lists. A line holding a word from one list alone does not count.
#[must_use]
pub fn out_of_memory(lines: &[String]) -> bool {
    lines.iter().any(|line| {
        let line = line.to_lowercase();
        OUT_OF_MEMORY.iter().any(|word| line.contains(word))
            && VENDOR.iter().any(|word| line.contains(word))
    })
}

/// A step S-12.38 takes after a start runs out of graphics memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// `--fit off`: the model server's own fitting is turned off.
    FitOff,
    /// `--parallel 1`: one request slot.
    OneSlot,
    /// `--flash-attn off`, and so a quantized value format as `f16`
    /// (S-11.8).
    FlashAttentionOff,
}

impl Step {
    /// The step's name in the load report's `fit_retries` (S-12.37).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::FitOff => "fit_off",
            Self::OneSlot => "one_slot",
            Self::FlashAttentionOff => "flash_attention_off",
        }
    }

    /// The canonical `llama-server` option the step sets.
    #[must_use]
    pub const fn option(self) -> &'static str {
        match self {
            Self::FitOff => "--fit",
            Self::OneSlot => "--parallel",
            Self::FlashAttentionOff => "--flash-attn",
        }
    }
}

/// The retry steps that apply to one load's start, in S-12.38's order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    steps: Vec<Step>,
    overridden: Vec<Step>,
}

impl Plan {
    /// The plan for a start that used the model server's own fitting
    /// (`fit_off` when true), had `slots` request slots in effect, and had
    /// flash attention on (`flash_attention` when true).
    #[must_use]
    pub fn new(fit_off: bool, slots: u32, flash_attention: bool) -> Self {
        Self::with_overrides(fit_off, slots, flash_attention, [])
    }

    /// The plan for the same start as [`Plan::new`], with the steps among
    /// `overridden` whose options `extra_args` overrides (S-11.3). A step
    /// that is not in the plan is not reported as overridden.
    #[must_use]
    pub fn with_overrides(
        fit_off: bool,
        slots: u32,
        flash_attention: bool,
        overridden: impl IntoIterator<Item = Step>,
    ) -> Self {
        let mut steps = Vec::new();
        if fit_off {
            steps.push(Step::FitOff);
        }
        if slots > 1 {
            steps.push(Step::OneSlot);
        }
        if flash_attention {
            steps.push(Step::FlashAttentionOff);
        }
        let overridden = overridden
            .into_iter()
            .filter(|step| steps.contains(step))
            .collect();
        Self { steps, overridden }
    }

    /// The next step after `retries` retries have been made, or `None` when
    /// none is left or the retry limit is reached.
    #[must_use]
    pub fn next(&self, retries: usize) -> Option<Step> {
        if retries >= MAX_RETRIES {
            return None;
        }
        self.steps.get(retries).copied()
    }

    /// The steps that apply, in order.
    #[must_use]
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The canonical option (`--fit`, `--parallel`, `--flash-attn`) that
    /// `extra_args` overrides for `step`, or `None` when the step is not
    /// overridden.
    #[must_use]
    pub fn overridden_option(&self, step: Step) -> Option<&'static str> {
        self.overridden.contains(&step).then(|| step.option())
    }
}

#[cfg(test)]
#[path = "retry-tests.rs"]
mod tests;
