//! The stand-in's decoder and detector (debug builds only). A speech
//! model's "file" is a small JSON script:
//! `{"words": ["ask", "not"], "delay_ms": 0, "fail": null}`. Each pass
//! gives the script's first words, one more per whole second of audio it
//! hears, after waiting `delay_ms`; with `fail`, every pass fails with that
//! message instead. The detector hears speech by loudness.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::speech::engine::{
    DecodeMode, DecodeOutput, DecodeRequest, Decoder, DetectorError, EnergyDetector, EnginePolicy,
    ModelFactory, SpeechDetector, TranscribeError,
};
use crate::speech::runtime::SileroSource;

/// How often a delayed pass checks whether it was cancelled.
const DELAY_STEP: Duration = Duration::from_millis(10);

/// One speech model's script.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Script {
    words: Vec<String>,
    #[serde(default)]
    delay_ms: u64,
    #[serde(default)]
    fail: Option<String>,
}

/// Makes the stand-in decoders from the speech models' scripts.
#[derive(Debug)]
pub(crate) struct StandInFactory {
    interim: PathBuf,
    final_model: Option<PathBuf>,
}

impl StandInFactory {
    /// The interim model's script and the final one's (none: the interim
    /// script again, as S-23.3's interim-only profile).
    pub(crate) fn new(interim: PathBuf, final_model: Option<PathBuf>) -> Self {
        Self {
            interim,
            final_model,
        }
    }
}

impl ModelFactory for StandInFactory {
    fn create(&self, mode: DecodeMode) -> Result<Box<dyn Decoder>, TranscribeError> {
        let path = match (mode, &self.final_model) {
            (DecodeMode::Final, Some(path)) => path,
            _ => &self.interim,
        };
        let script =
            read(path).map_err(|source| TranscribeError::load_model(path.clone(), source))?;
        Ok(Box::new(StandInDecoder(script)))
    }
}

fn read(path: &Path) -> Result<Script, std::io::Error> {
    let text = std::fs::read_to_string(path)?;
    serde_json::from_str(&text).map_err(std::io::Error::other)
}

/// One stand-in decoder.
#[derive(Debug)]
struct StandInDecoder(Script);

impl Decoder for StandInDecoder {
    fn decode(&mut self, request: DecodeRequest) -> Result<DecodeOutput, TranscribeError> {
        let cancelled = || {
            request
                .cancellation()
                .is_some_and(|flag| flag.load(Ordering::Acquire))
        };
        if cancelled() {
            return Err(failure("decode cancelled before the stand-in started"));
        }
        let (started, delay) = (Instant::now(), Duration::from_millis(self.0.delay_ms));
        while started.elapsed() < delay {
            // Short steps, so a stop ends the wait as whisper's abort does.
            if cancelled() {
                return Err(failure("decode cancelled during the stand-in's delay"));
            }
            std::thread::sleep(DELAY_STEP.min(delay.saturating_sub(started.elapsed())));
        }
        if let Some(message) = &self.0.fail {
            return Err(failure(message));
        }
        let heard = request.samples().len() / EnginePolicy::SAMPLE_RATE;
        let words = self.0.words.iter().take(heard);
        Ok(DecodeOutput::new(
            words.map(String::as_str).collect::<Vec<_>>().join(" "),
        ))
    }
}

fn failure(message: &str) -> TranscribeError {
    TranscribeError::inference(std::io::Error::other(message.to_owned()))
}

/// The stand-in's voice-activity "model": any file there; speech is heard
/// by loudness.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Loudness;

impl SileroSource for Loudness {
    fn load(&self, model: &Path) -> Result<Box<dyn SpeechDetector>, DetectorError> {
        if !model.is_file() {
            return Err(DetectorError::load(format!(
                "no stand-in voice-activity file at {}",
                model.display()
            )));
        }
        Ok(Box::new(EnergyDetector))
    }
}
