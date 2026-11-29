//! The settings of one decoding pass, over whisper's defaults.

use std::ffi::{CString, c_int, c_void};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{WhisperError, raw};

/// How a pass picks its words.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SamplingStrategy {
    /// Greedy decoding, weighing `best_of` candidates.
    Greedy {
        /// The candidates weighed at each step.
        best_of: c_int,
    },
}

impl SamplingStrategy {
    pub(crate) fn native_value(self) -> c_int {
        match self {
            Self::Greedy { .. } => 0,
        }
    }
}

/// The settings of one decoding pass; anything not set keeps whisper's
/// default.
#[derive(Debug)]
pub(crate) struct FullParams {
    pub(crate) strategy: SamplingStrategy,
    language: Option<CString>,
    initial_prompt: Option<CString>,
    translate: Option<bool>,
    no_context: Option<bool>,
    single_segment: Option<bool>,
    no_timestamps: Option<bool>,
    print_special: Option<bool>,
    print_progress: Option<bool>,
    print_realtime: Option<bool>,
    print_timestamps: Option<bool>,
    suppress_blank: Option<bool>,
    suppress_nst: Option<bool>,
    temperature_inc: Option<f32>,
    audio_ctx: Option<c_int>,
    max_tokens: Option<c_int>,
    n_threads: Option<c_int>,
    token_timestamps: Option<bool>,
    abort_flag: Option<Arc<AtomicBool>>,
}

impl FullParams {
    /// whisper's defaults for `strategy`.
    pub(crate) fn new(strategy: SamplingStrategy) -> Self {
        Self {
            strategy,
            language: None,
            initial_prompt: None,
            translate: None,
            no_context: None,
            single_segment: None,
            no_timestamps: None,
            print_special: None,
            print_progress: None,
            print_realtime: None,
            print_timestamps: None,
            suppress_blank: None,
            suppress_nst: None,
            temperature_inc: None,
            audio_ctx: None,
            max_tokens: None,
            n_threads: None,
            token_timestamps: None,
            abort_flag: None,
        }
    }

    /// The spoken language (English only, S-23.1); never detected.
    ///
    /// # Errors
    /// [`WhisperError::InteriorNull`] for a null byte.
    pub(crate) fn set_language(&mut self, language: &str) -> Result<(), WhisperError> {
        self.language =
            Some(
                CString::new(language).map_err(|source| WhisperError::InteriorNull {
                    value: "whisper language",
                    source,
                })?,
            );
        Ok(())
    }

    /// The prompt that guides the pass (the vocabulary and the text so far).
    ///
    /// # Errors
    /// [`WhisperError::InteriorNull`] for a null byte.
    pub(crate) fn set_initial_prompt(&mut self, prompt: &str) -> Result<(), WhisperError> {
        self.initial_prompt =
            Some(
                CString::new(prompt).map_err(|source| WhisperError::InteriorNull {
                    value: "whisper initial prompt",
                    source,
                })?,
            );
        Ok(())
    }

    /// Whether whisper translates into English.
    pub(crate) fn set_translate(&mut self, value: bool) {
        self.translate = Some(value);
    }

    /// Whether whisper forgets the last pass's text.
    pub(crate) fn set_no_context(&mut self, value: bool) {
        self.no_context = Some(value);
    }

    /// Whether the whole pass gives one segment.
    pub(crate) fn set_single_segment(&mut self, value: bool) {
        self.single_segment = Some(value);
    }

    /// Whether time tokens are left out.
    pub(crate) fn set_no_timestamps(&mut self, value: bool) {
        self.no_timestamps = Some(value);
    }

    /// Whether whisper prints special tokens itself.
    pub(crate) fn set_print_special(&mut self, value: bool) {
        self.print_special = Some(value);
    }

    /// Whether whisper prints its progress itself.
    pub(crate) fn set_print_progress(&mut self, value: bool) {
        self.print_progress = Some(value);
    }

    /// Whether whisper prints text as it decodes.
    pub(crate) fn set_print_realtime(&mut self, value: bool) {
        self.print_realtime = Some(value);
    }

    /// Whether whisper prints times beside its text.
    pub(crate) fn set_print_timestamps(&mut self, value: bool) {
        self.print_timestamps = Some(value);
    }

    /// Whether blank tokens are held back.
    pub(crate) fn set_suppress_blank(&mut self, value: bool) {
        self.suppress_blank = Some(value);
    }

    /// Whether non-speech tokens are held back.
    pub(crate) fn set_suppress_nst(&mut self, value: bool) {
        self.suppress_nst = Some(value);
    }

    /// The temperature step of retries; zero or less turns retries off.
    pub(crate) fn set_temperature_inc(&mut self, value: f32) {
        self.temperature_inc = Some(value);
    }

    /// The encoder's audio context in frames; zero keeps the model's whole
    /// 1500, and more fails the pass.
    pub(crate) fn set_audio_ctx(&mut self, value: c_int) {
        self.audio_ctx = Some(value);
    }

    /// The most text tokens per segment; zero is no limit.
    pub(crate) fn set_max_tokens(&mut self, value: c_int) {
        self.max_tokens = Some(value);
    }

    /// The processor threads of the pass.
    pub(crate) fn set_n_threads(&mut self, value: c_int) {
        self.n_threads = Some(value);
    }

    /// Whether whisper works out each token's time.
    pub(crate) fn set_token_timestamps(&mut self, value: bool) {
        self.token_timestamps = Some(value);
    }

    /// Ends the pass early once `flag` reads true. whisper reads it after
    /// each encoder pass and decoder step, never inside one, and a stopped
    /// pass fails with [`WhisperError::Inference`].
    pub(crate) fn set_abort_flag(&mut self, flag: Arc<AtomicBool>) {
        self.abort_flag = Some(flag);
    }

    /// Writes the settings into whisper's defaults; the pointers written
    /// point into `self`, which must outlive the pass.
    pub(crate) fn apply(&self, native: &mut raw::FullParams) {
        let SamplingStrategy::Greedy { best_of } = self.strategy;
        native.greedy.best_of = best_of;
        if let Some(language) = &self.language {
            native.language = language.as_ptr();
            native.detect_language = false;
        }
        native.initial_prompt = self
            .initial_prompt
            .as_ref()
            .map_or(ptr::null(), |value| value.as_ptr());
        set(&mut native.translate, self.translate);
        set(&mut native.no_context, self.no_context);
        set(&mut native.single_segment, self.single_segment);
        set(&mut native.no_timestamps, self.no_timestamps);
        set(&mut native.print_special, self.print_special);
        set(&mut native.print_progress, self.print_progress);
        set(&mut native.print_realtime, self.print_realtime);
        set(&mut native.print_timestamps, self.print_timestamps);
        set(&mut native.suppress_blank, self.suppress_blank);
        set(&mut native.suppress_nst, self.suppress_nst);
        set(&mut native.temperature_inc, self.temperature_inc);
        set(&mut native.audio_ctx, self.audio_ctx);
        set(&mut native.max_tokens, self.max_tokens);
        set(&mut native.n_threads, self.n_threads);
        set(&mut native.token_timestamps, self.token_timestamps);
        if let Some(flag) = &self.abort_flag {
            native.abort_callback = Some(abort_requested);
            native.abort_callback_user_data = Arc::as_ptr(flag).cast_mut().cast();
        }
    }
}

/// b4938's `ggml_abort_callback` installed for an abort flag: `data` is
/// the flag's address, and `true` ends the pass. Never panics (unwinding
/// across C ends the process): no locks, no unwrap.
extern "C" fn abort_requested(data: *mut c_void) -> bool {
    if data.is_null() {
        return false;
    }
    // SAFETY: `FullParams::apply` passes `Arc::as_ptr` of the flag its
    // params own, and `WhisperState::full` borrows those params for the
    // whole whisper call that calls this, so `data` is a live `AtomicBool`;
    // null returned above.
    let flag = unsafe { &*data.cast::<AtomicBool>() };
    flag.load(Ordering::Acquire)
}

fn set<T: Copy>(target: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *target = value;
    }
}

#[cfg(test)]
#[path = "params-tests.rs"]
mod tests;
