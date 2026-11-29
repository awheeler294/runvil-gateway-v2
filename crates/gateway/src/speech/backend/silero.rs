//! The Silero voice-activity detector on whisper.cpp's streaming detector
//! (S-23.4's voice-activity model; S-23.7's silences).

use std::path::Path;

use crate::speech::engine::{DetectorError, SpeechDetector};
use crate::speech::runtime::SileroSource;
use crate::speech::whisper::{VadContext, WhisperLibrary};

/// A chunk at or above this probability starts speech.
const SPEECH_START_PROBABILITY: f32 = 0.5;
/// Speech holds until a chunk falls below this probability.
const SPEECH_END_PROBABILITY: f32 = 0.35;

/// Judges 512-sample chunks of 16 kHz audio with the Silero model, whose
/// state carries from each chunk to the next.
#[derive(Debug)]
pub(crate) struct SileroDetector {
    context: VadContext,
    hysteresis: Hysteresis,
}

impl SileroDetector {
    /// Loads the Silero model at `model` through `library`. whisper reads
    /// the file without checking it, so it must already match its pin.
    ///
    /// # Errors
    /// [`DetectorError::Load`] when whisper cannot load it.
    pub(crate) fn new(library: &WhisperLibrary, model: &Path) -> Result<Self, DetectorError> {
        let context = VadContext::new(library, model)
            .map_err(|error| DetectorError::load(error.to_string()))?;
        Ok(Self {
            context,
            hysteresis: Hysteresis::default(),
        })
    }
}

/// The whisper library opens a Silero detector for each take.
impl SileroSource for WhisperLibrary {
    fn load(&self, model: &Path) -> Result<Box<dyn SpeechDetector>, DetectorError> {
        Ok(Box::new(SileroDetector::new(self, model)?))
    }
}

impl SpeechDetector for SileroDetector {
    fn classify(&mut self, chunk: &[f32]) -> Result<bool, DetectorError> {
        let probability = self
            .context
            .detect_chunk(chunk)
            .map_err(|error| DetectorError::inference(error.to_string()))?;
        Ok(self.hysteresis.decide(validated(probability)?))
    }
}

/// Speech starts at [`SPEECH_START_PROBABILITY`] and holds until a chunk
/// falls below [`SPEECH_END_PROBABILITY`]: in between, the last decision
/// stays.
#[derive(Clone, Copy, Debug, Default)]
struct Hysteresis {
    speaking: bool,
}

impl Hysteresis {
    fn decide(&mut self, probability: f32) -> bool {
        let threshold = if self.speaking {
            SPEECH_END_PROBABILITY
        } else {
            SPEECH_START_PROBABILITY
        };
        self.speaking = probability >= threshold;
        self.speaking
    }
}

/// `probability` when it lies in 0 to 1. A failed window still reports
/// success, so any other value is a failure.
fn validated(probability: f32) -> Result<f32, DetectorError> {
    if (0.0..=1.0).contains(&probability) {
        Ok(probability)
    } else {
        Err(DetectorError::inference(format!(
            "Silero probability {probability} is outside 0 to 1"
        )))
    }
}

#[cfg(test)]
#[path = "silero-tests.rs"]
mod tests;
