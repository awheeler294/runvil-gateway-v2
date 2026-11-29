//! Each role's decoding settings: the interim role fits each pass to the
//! `[stt] window_seconds` window (S-23.2); the final role keeps whisper's
//! own settings for an accurate pass (S-23.7).

use std::ffi::c_int;
use std::num::NonZeroUsize;

use crate::speech::engine::EnginePolicy;
use crate::speech::whisper::FullParams;

/// b4938 builds its fallback temperature ladder only for a step above zero.
const NO_TEMPERATURE_FALLBACK: f32 = 0.0;
const ENCODER_FRAMES_PER_SECOND: u64 = 50;
const SAMPLES_PER_ENCODER_FRAME: u64 = EnginePolicy::SAMPLE_RATE as u64 / ENCODER_FRAMES_PER_SECOND;
const AUDIO_CTX_MARGIN_FRAMES: u64 = 128;
const AUDIO_CTX_BLOCK_FRAMES: u64 = 64;
const MIN_AUDIO_CTX_FRAMES: u64 = 512;
/// Every whisper model's encoder context; a larger one fails the pass.
const FULL_AUDIO_CTX_FRAMES: u64 = 1500;
const INTERIM_TOKENS_PER_SECOND: u64 = 4;
const MAX_DECODE_THREADS: usize = 4;

/// The settings one role applies to every pass; `None` keeps whisper's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RoleProfile {
    single_segment: bool,
    temperature_inc: Option<f32>,
    /// Whether each pass fits whisper's encoder context to its own audio.
    fit_audio_ctx: bool,
    pub(crate) max_tokens: Option<c_int>,
    pub(crate) n_threads: c_int,
    /// Whether each pass times its tokens, which word ends need. b4938
    /// times no tokens while `no_timestamps` is set, so it is cleared too.
    pub(crate) token_timestamps: bool,
}

impl RoleProfile {
    /// The interim role for a `window_seconds` window on `cores` cores.
    pub(crate) fn interim(window_seconds: u64, cores: usize) -> Self {
        let max_tokens = window_seconds.saturating_mul(INTERIM_TOKENS_PER_SECOND);
        Self {
            single_segment: true,
            temperature_inc: Some(NO_TEMPERATURE_FALLBACK),
            fit_audio_ctx: true,
            max_tokens: Some(c_int::try_from(max_tokens).unwrap_or(c_int::MAX)),
            n_threads: decode_threads(cores),
            token_timestamps: true,
        }
    }

    /// The final role on `cores` cores.
    pub(crate) fn final_pass(cores: usize) -> Self {
        Self {
            single_segment: false,
            temperature_inc: None,
            fit_audio_ctx: false,
            max_tokens: None,
            n_threads: decode_threads(cores),
            token_timestamps: false,
        }
    }

    /// Sets the role's settings on `params` for a pass over `samples`.
    pub(crate) fn apply(&self, params: &mut FullParams, samples: usize) {
        params.set_single_segment(self.single_segment);
        params.set_n_threads(self.n_threads);
        if let Some(value) = self.temperature_inc {
            params.set_temperature_inc(value);
        }
        if self.fit_audio_ctx
            && let Some(value) = interim_audio_ctx(samples)
        {
            params.set_audio_ctx(value);
        }
        if let Some(value) = self.max_tokens {
            params.set_max_tokens(value);
        }
        if self.token_timestamps {
            params.set_token_timestamps(true);
            params.set_no_timestamps(false);
        }
    }
}

/// Encoder frames covering `samples` plus a margin, in whole blocks; `None`
/// when that reaches past the model's full context.
fn interim_audio_ctx(samples: usize) -> Option<c_int> {
    let frames = u64::try_from(samples)
        .unwrap_or(u64::MAX)
        .div_ceil(SAMPLES_PER_ENCODER_FRAME)
        .saturating_add(AUDIO_CTX_MARGIN_FRAMES)
        .div_ceil(AUDIO_CTX_BLOCK_FRAMES)
        .saturating_mul(AUDIO_CTX_BLOCK_FRAMES)
        .max(MIN_AUDIO_CTX_FRAMES);
    if frames > FULL_AUDIO_CTX_FRAMES {
        return None;
    }
    c_int::try_from(frames).ok()
}

/// Processor threads for one role, leaving the other half of `cores` to
/// the other role.
fn decode_threads(cores: usize) -> c_int {
    let threads = (cores / 2).clamp(1, MAX_DECODE_THREADS);
    c_int::try_from(threads).unwrap_or(1)
}

/// The cores this process may use; one when the system cannot say.
pub(crate) fn available_cores() -> usize {
    std::thread::available_parallelism().map_or(1, NonZeroUsize::get)
}

#[cfg(test)]
#[path = "profile-tests.rs"]
mod tests;
