//! The window, the interval and the start-up limit, checked.

use std::time::Duration;

use super::TranscribeError;

/// Below this loudness a stretch counts as silence: a decoder would invent
/// words rather than transcribe it.
const SILENCE_RMS: f64 = 0.001;
/// How long both models get to load (the spec is silent; PLAN-32.md
/// section 5 keeps Vinnie's two minutes).
const STARTUP_TIMEOUT: Duration = Duration::from_secs(120);

/// The speech workers' settings, checked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EnginePolicy {
    window_samples: usize,
    interval: Duration,
    startup_timeout: Duration,
    gpu_available: bool,
}

impl EnginePolicy {
    /// The audio rate the decoders take.
    pub(crate) const SAMPLE_RATE: usize = 16_000;

    /// The least audio an interim pass is worth running on.
    pub(crate) const MIN_WINDOW_SAMPLES: usize = Self::SAMPLE_RATE / 2;

    /// The samples a detector judges at once: 32 ms.
    pub(crate) const DETECTOR_CHUNK_SAMPLES: usize = 512;

    /// `[stt]`'s `window_seconds` and `interval_ms` (S-23.2), and whether
    /// the runtime runs on a graphics card.
    ///
    /// # Errors
    /// [`TranscribeError::InvalidConfig`] for zero or too large a value.
    pub(crate) fn new(
        window_seconds: u64,
        interval_ms: u64,
        gpu_available: bool,
    ) -> Result<Self, TranscribeError> {
        let invalid = |why: &str| TranscribeError::InvalidConfig(why.to_owned());
        if window_seconds == 0 {
            return Err(invalid("stt.window_seconds must be at least 1"));
        }
        if interval_ms == 0 {
            return Err(invalid("stt.interval_ms must be at least 1"));
        }
        let window_samples = usize::try_from(window_seconds)
            .ok()
            .and_then(|seconds| seconds.checked_mul(Self::SAMPLE_RATE))
            .ok_or_else(|| invalid("stt.window_seconds is too large"))?;
        Ok(Self {
            window_samples,
            interval: Duration::from_millis(interval_ms),
            startup_timeout: STARTUP_TIMEOUT,
            gpu_available,
        })
    }

    /// A shorter (or impossible) start-up limit, for tests.
    #[cfg(test)]
    pub(crate) fn with_startup_timeout(mut self, timeout: Duration) -> Self {
        self.startup_timeout = timeout;
        self
    }

    /// The samples in the sliding interim window.
    pub(crate) fn window_samples(self) -> usize {
        self.window_samples
    }

    /// How often interim passes run.
    pub(crate) fn interval(self) -> Duration {
        self.interval
    }

    /// How long both models together get to load.
    pub(crate) fn startup_timeout(self) -> Duration {
        self.startup_timeout
    }

    /// Whether the runtime runs on a graphics card.
    pub(crate) fn gpu_available(self) -> bool {
        self.gpu_available
    }

    /// Whether `samples` are quiet enough to count as silence.
    pub(crate) fn is_silence(samples: &[f32]) -> bool {
        rms(samples) < SILENCE_RMS
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "audio buffers are far below 2^53 samples"
)]
fn rms(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let energy: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (energy / samples.len() as f64).sqrt()
}
