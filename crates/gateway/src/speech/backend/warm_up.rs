//! The discarded pass a new decoder runs before its first real one, so
//! whisper's first-pass set-up happens at load, not on the first take.

use super::{WhisperDecoder, transcribe_blocking};
use crate::speech::engine::{EnginePolicy, TranscribeError};

/// One second of audio.
const WARM_UP_SAMPLES: usize = EnginePolicy::SAMPLE_RATE;
/// The noise's peak. Its loudness, about 0.006, clears the silence gate's
/// 0.001, as every buffer a real pass hands whisper does.
const WARM_UP_PEAK: f32 = 0.01;
const WARM_UP_SCALE: f32 = WARM_UP_PEAK / 32_768.0;
const WARM_UP_SEED: u32 = 0x9E37_79B9;

impl WhisperDecoder {
    /// Runs one pass over the warm-up noise with this decoder's settings
    /// and drops its text.
    pub(super) fn warm_up(&mut self) -> Result<(), TranscribeError> {
        transcribe_blocking(
            &mut self.state,
            &warm_up_samples(),
            None,
            &self.profile,
            None,
        )?;
        Ok(())
    }
}

/// One second of quiet xorshift noise, the same each time.
pub(super) fn warm_up_samples() -> Vec<f32> {
    let mut state = WARM_UP_SEED;
    (0..WARM_UP_SAMPLES)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let [high, low, ..] = state.to_be_bytes();
            f32::from(i16::from_be_bytes([high, low])) * WARM_UP_SCALE
        })
        .collect()
}
