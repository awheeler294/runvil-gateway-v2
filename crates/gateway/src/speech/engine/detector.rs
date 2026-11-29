//! Speech or silence, one chunk at a time.

use std::fmt;

use super::DetectorError;

/// Says whether each chunk of a stream holds speech. Chunks of
/// [`EnginePolicy::DETECTOR_CHUNK_SAMPLES`](super::EnginePolicy::DETECTOR_CHUNK_SAMPLES)
/// come in order, so a detector may carry state from one to the next.
pub(crate) trait SpeechDetector: fmt::Debug + Send {
    /// Whether `chunk` holds speech.
    ///
    /// # Errors
    /// [`DetectorError::Inference`] when the chunk cannot be judged.
    fn classify(&mut self, chunk: &[f32]) -> Result<bool, DetectorError>;
}

/// A test detector (debug builds only; the stand-in uses it): speech
/// wherever [`EnginePolicy::is_silence`](super::EnginePolicy::is_silence)
/// finds none.
#[cfg(debug_assertions)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EnergyDetector;

#[cfg(debug_assertions)]
impl SpeechDetector for EnergyDetector {
    fn classify(&mut self, chunk: &[f32]) -> Result<bool, DetectorError> {
        Ok(!super::EnginePolicy::is_silence(chunk))
    }
}
