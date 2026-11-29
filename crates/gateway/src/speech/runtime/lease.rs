//! A session's borrow of the runtime, and a pass's count that outlasts a
//! session that stops waiting for it.

use std::sync::Arc;
use std::time::Duration;

use super::SpeechRuntime;
use crate::speech::admission::{AdmissionLease, JobLease, SessionEpoch};
use crate::speech::engine::{
    DecodeOutput, DecodeRequest, DetectorError, SpeechDetector, TranscribeError,
};

/// One admitted session's borrow of the runtime; copies share its count.
#[derive(Debug, Clone)]
pub(crate) struct Lease {
    // Fields drop in order: the runtime before the count, so a stop that
    // sees no count left holds the runtime's last reference.
    runtime: Arc<SpeechRuntime>,
    admission: AdmissionLease,
}

impl Lease {
    pub(super) fn new(runtime: Arc<SpeechRuntime>, admission: AdmissionLease) -> Self {
        Self { runtime, admission }
    }

    /// The `[stt] vocabulary`.
    pub(crate) fn guidance(&self) -> &[String] {
        &self.runtime.guidance
    }

    /// Opens a detector of the runtime's voice-activity model for one take.
    /// Blocks its thread (whisper reads the model file): call it in
    /// `spawn_blocking` (milestones 20.6 and 20.10).
    ///
    /// # Errors
    /// [`DetectorError::Load`] when it does not open.
    pub(crate) fn speech_detector(&self) -> Result<Box<dyn SpeechDetector>, DetectorError> {
        self.runtime.silero.open()
    }

    /// The samples in an interim pass (`[stt] window_seconds`).
    pub(crate) fn window_samples(&self) -> usize {
        self.runtime.engine.window_samples()
    }

    /// The time between interim passes (`[stt] interval_ms`).
    pub(crate) fn interval(&self) -> Duration {
        self.runtime.engine.interval()
    }

    /// The session's cancellation.
    pub(crate) fn epoch(&self) -> &SessionEpoch {
        self.admission.epoch()
    }

    /// Waits until the stop ends the session.
    pub(crate) async fn cancelled(&self) {
        self.epoch().cancelled().await;
    }

    /// Runs `request` on its worker, counted until the worker is done even
    /// when the session stops waiting; the stop makes it fail at once.
    ///
    /// # Errors
    /// The engine's failure, or [`TranscribeError::Inference`] once
    /// stopping.
    pub(crate) async fn decode(
        &self,
        request: DecodeRequest,
    ) -> Result<DecodeOutput, TranscribeError> {
        let job = self.own_job().ok_or_else(unavailable)?;
        let epoch = self.epoch().clone();
        let request = request.with_cancellation(epoch.cancellation_flag());
        let (reply, result) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            if reply.is_closed() {
                return;
            }
            let result = job.runtime.engine.decode(request).await;
            drop(job);
            drop(reply.send(result));
        });
        tokio::select! {
            biased;
            () = epoch.cancelled() => Err(unavailable()),
            result = result => result.unwrap_or_else(|_| Err(unavailable())),
        }
    }

    fn own_job(&self) -> Option<Job> {
        Some(Job {
            runtime: Arc::clone(&self.runtime),
            _count: self.admission.own_job()?,
        })
    }
}

/// One pass's hold on the runtime, counted until it drops.
#[derive(Debug)]
struct Job {
    // The runtime drops before the count, as in [`Lease`].
    runtime: Arc<SpeechRuntime>,
    _count: JobLease,
}

fn unavailable() -> TranscribeError {
    TranscribeError::inference(std::io::Error::other("the speech runtime is stopping"))
}
