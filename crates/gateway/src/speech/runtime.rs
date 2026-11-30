//! The one speech runtime a start publishes (S-23.5): the speech workers,
//! the `[stt] vocabulary`, the voice-activity model, and admission. A
//! session borrows it through a [`Lease`]; the stop ends the sessions, waits
//! for them and their passes, then retires the workers (S-1.24). Ported,
//! trimmed, from Vinnie's `stt/api/src/generation*.rs` (spec R-95): the
//! speech load (milestone 20.6) builds and publishes it once; the model
//! names and status stay with [`crate::speech::Speech`].

mod lease;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

pub(crate) use lease::Lease;

use crate::speech::admission::AdmissionGate;
use crate::speech::engine::{
    DetectorError, EnginePolicy, ModelFactory, SpeechDetector, SttEngine, TranscribeError,
};

/// Opens the voice-activity detector each take judges speech with: the
/// whisper library (`speech::backend::silero`) or the stand-in's loudness.
pub(crate) trait SileroSource: fmt::Debug + Send + Sync {
    /// A detector from the checked model at `model`.
    ///
    /// # Errors
    /// [`DetectorError::Load`] when the model does not load.
    fn load(&self, model: &Path) -> Result<Box<dyn SpeechDetector>, DetectorError>;
}

/// The checked voice-activity model and what opens it.
#[derive(Debug, Clone)]
pub(crate) struct Silero {
    model: PathBuf,
    source: Arc<dyn SileroSource>,
}

impl Silero {
    /// The model at `model`, opened through `source`.
    pub(crate) fn new(model: PathBuf, source: Arc<dyn SileroSource>) -> Self {
        Self { model, source }
    }

    fn open(&self) -> Result<Box<dyn SpeechDetector>, DetectorError> {
        self.source.load(&self.model)
    }
}

/// Why a runtime could not be built (S-23.5's step "loading the speech
/// engine").
#[derive(Debug, thiserror::Error)]
pub(crate) enum RuntimeError {
    /// The voice-activity model did not load.
    #[error(transparent)]
    Detector(DetectorError),
    /// A speech model or worker did not start.
    #[error(transparent)]
    Engine(TranscribeError),
}

/// The speech workers and everything a session needs from the start.
#[derive(Debug)]
pub(crate) struct SpeechRuntime {
    engine: SttEngine,
    guidance: Arc<[String]>,
    silero: Silero,
    admission: Arc<AdmissionGate>,
}

impl SpeechRuntime {
    /// Checks the voice-activity model loads, then starts the workers.
    /// Blocks its thread (the engine's start): call it in `spawn_blocking`.
    ///
    /// # Errors
    /// [`RuntimeError::Detector`], or [`RuntimeError::Engine`] with the
    /// engine's failure.
    pub(crate) fn build(
        factory: impl ModelFactory,
        policy: EnginePolicy,
        guidance: Vec<String>,
        silero: Silero,
    ) -> Result<Self, RuntimeError> {
        // Each take opens its own detector; this one only proves it opens.
        drop(silero.open().map_err(RuntimeError::Detector)?);
        let engine = SttEngine::new(factory, policy).map_err(RuntimeError::Engine)?;
        Ok(Self {
            engine,
            guidance: guidance.into(),
            silero,
            admission: Arc::new(AdmissionGate::default()),
        })
    }

    /// Joins the workers, waiting for a running pass.
    fn retire(&self) {
        if let Err(error) = self.engine.shutdown() {
            tracing::error!(%error, "the speech workers did not stop cleanly");
        }
    }

    /// Whether the runtime runs on a graphics card (S-23.6's `gpu`).
    pub(crate) fn gpu(&self) -> bool {
        self.engine.gpu_transcription_available()
    }
}

/// The published runtime, once the speech load has built it.
#[derive(Debug, Default)]
pub(crate) struct Runtime {
    active: RwLock<Option<Arc<SpeechRuntime>>>,
}

impl Runtime {
    /// Publishes `runtime` for sessions to borrow, and says so. While one is
    /// published, a second is refused and its workers stopped (this then
    /// blocks its thread, as [`Self::shutdown`] does).
    pub(crate) fn publish(&self, runtime: SpeechRuntime) -> bool {
        let mut active = self.active.write().unwrap_or_else(PoisonError::into_inner);
        if active.is_some() {
            drop(active);
            tracing::debug!("a second speech runtime was refused; one is already published");
            runtime.retire();
            return false;
        }
        *active = Some(Arc::new(runtime));
        true
    }

    /// Admits one session; `None` before publishing or once stopping.
    pub(crate) fn active(&self) -> Option<Lease> {
        let active = self.active.read().unwrap_or_else(PoisonError::into_inner);
        let runtime = active.as_ref()?;
        let admission = runtime.admission.admit()?;
        Some(Lease::new(Arc::clone(runtime), admission))
    }

    /// Stops admitting and cancels the open sessions, without waiting.
    pub(crate) fn end_sessions(&self) {
        let active = self.active.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(runtime) = active.as_ref() {
            runtime.admission.shutdown();
        }
    }

    /// Stops admitting, ends the open sessions, waits for them and their
    /// passes, then joins the workers. Blocks its thread: call it in
    /// `spawn_blocking`.
    pub(crate) fn shutdown(&self) {
        let Some(runtime) = self
            .active
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        else {
            return;
        };
        runtime.admission.shutdown();
        runtime.admission.wait_until_idle();
        self.active
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .take_if(|active| Arc::ptr_eq(active, &runtime));
        runtime.retire();
    }
}

#[cfg(test)]
#[path = "runtime-tests.rs"]
mod tests;
