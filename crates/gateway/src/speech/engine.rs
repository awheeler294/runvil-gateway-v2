//! The two speech workers (S-23.5, S-23.7): one thread for the quick
//! interim passes and one for the accurate final passes, each owning its
//! decoder and a queue of up to 8 waiting passes. [`SttEngine`] holds
//! them; the back end supplies the decoders through a [`ModelFactory`],
//! and a [`SpeechDetector`] judges speech chunk by chunk. Ported from
//! Vinnie's `stt/engine` (spec R-95).
//!
//! Its rules:
//! - A pass carries everything it needs ([`DecodeRequest`]): a worker
//!   keeps no vocabulary, history, text or session between passes.
//! - Decoders stay on the threads that made them. Callers hand over owned
//!   audio and await the answer without blocking the runtime.
//! - The Gateway runs on one runtime thread, so the two blocking calls,
//!   [`SttEngine::new`] (it waits up to the start-up limit for both models
//!   to load) and [`SttEngine::shutdown`] (it waits for a running pass),
//!   run in `spawn_blocking`, never on the runtime thread itself.
//! - A model still loading cannot be interrupted: at the start-up limit its
//!   worker is let go to finish on its own, and the failure says which
//!   model was late. A normal shutdown joins every worker and reports a
//!   panic.

mod decoder;
mod detector;
mod error;
mod policy;
#[cfg(test)]
mod scripted;
mod worker;

use std::sync::Arc;
use std::time::Instant;

pub(crate) use decoder::{DecodeMode, DecodeOutput, DecodeRequest, Decoder, ModelFactory};
#[cfg(test)]
pub(crate) use detector::EnergyDetector;
#[cfg_attr(not(test), expect(unused_imports, reason = "used from milestone 20.5"))]
pub(crate) use detector::SpeechDetector;
pub(crate) use error::{DetectorError, TranscribeError};
pub(crate) use policy::EnginePolicy;
use worker::{Started, Transcriber};

/// The speech workers: the interim one always, the final one when the
/// back end has a final decoder.
#[derive(Debug)]
pub(crate) struct SttEngine {
    interim: Transcriber,
    final_pass: Option<Transcriber>,
    policy: EnginePolicy,
}

impl SttEngine {
    /// Starts both workers, each loading its decoder on its own thread, and
    /// waits for both within the start-up limit. Blocks its thread: call it
    /// in `spawn_blocking`.
    ///
    /// # Errors
    /// The back end's failure to load, a panic while loading
    /// ([`TranscribeError::WorkerPanicked`]), a model late for the limit
    /// ([`TranscribeError::InterimStartupTimedOut`],
    /// [`TranscribeError::FinalStartupTimedOut`]), both workers failing
    /// ([`TranscribeError::StartupFailures`]), or a thread that could not
    /// start.
    pub(crate) fn new(
        factory: impl ModelFactory,
        policy: EnginePolicy,
    ) -> Result<Self, TranscribeError> {
        let deadline = Instant::now()
            .checked_add(policy.startup_timeout())
            .ok_or_else(|| {
                TranscribeError::InvalidConfig("stt.startup_timeout is too large".to_owned())
            })?;
        let factory: Arc<dyn ModelFactory> = Arc::new(factory);
        let (interim, interim_started) =
            Transcriber::spawn("stt-interim", Arc::clone(&factory), DecodeMode::Interim)?;
        // Should this fail, dropping `interim` lets its worker go.
        let (accurate, final_started) =
            Transcriber::spawn("stt-final", factory, DecodeMode::Final)?;
        let interim_outcome = outcome(&interim_started, DecodeMode::Interim, deadline);
        let final_outcome = outcome(&final_started, DecodeMode::Final, deadline);
        let interim_late = timed_out(&interim_outcome);
        let final_late = timed_out(&final_outcome);
        match pair(interim_outcome, final_outcome) {
            Ok(has_final) => {
                let final_pass = if has_final {
                    Some(accurate)
                } else {
                    accurate.shutdown()?;
                    None
                };
                Ok(Self {
                    interim,
                    final_pass,
                    policy,
                })
            }
            Err(error) => {
                // A worker that started is joined, so its decoder is gone
                // before this returns; a late one is let go. A panic seen
                // while joining adds nothing to the start-up failure.
                for (worker, late) in [(interim, interim_late), (accurate, final_late)] {
                    if !late {
                        drop(worker.shutdown());
                    }
                }
                Err(error)
            }
        }
    }

    /// Whether there is a final worker.
    pub(crate) fn has_final_pass(&self) -> bool {
        self.final_pass.is_some()
    }

    /// Whether the runtime runs on a graphics card.
    pub(crate) fn gpu_transcription_available(&self) -> bool {
        self.policy.gpu_available()
    }

    /// The samples in the sliding interim window.
    pub(crate) fn window_samples(&self) -> usize {
        self.policy.window_samples()
    }

    /// How often interim passes run.
    pub(crate) fn interval(&self) -> std::time::Duration {
        self.policy.interval()
    }

    /// Runs `request` on its worker.
    ///
    /// # Errors
    /// The decoder's failure, [`TranscribeError::Overloaded`] when 8 passes
    /// already wait, [`TranscribeError::WorkerGone`], or
    /// [`TranscribeError::InvalidConfig`] for a final pass with no final
    /// worker.
    pub(crate) async fn decode(
        &self,
        request: DecodeRequest,
    ) -> Result<DecodeOutput, TranscribeError> {
        match (request.mode(), &self.final_pass) {
            (DecodeMode::Interim, _) => self.interim.transcribe(request).await,
            (DecodeMode::Final, Some(final_pass)) => final_pass.transcribe(request).await,
            (DecodeMode::Final, None) => Err(TranscribeError::InvalidConfig(
                "the final decoder is not configured".to_owned(),
            )),
        }
    }

    /// Closes both queues and joins both threads, waiting for a running
    /// pass. Blocks its thread: call it in `spawn_blocking`. Calling it
    /// again changes nothing; dropping the engine instead lets the workers
    /// go without waiting.
    ///
    /// # Errors
    /// [`TranscribeError::ShutdownPanicked`] when a worker had panicked;
    /// both are joined anyway.
    pub(crate) fn shutdown(&self) -> Result<(), TranscribeError> {
        let interim = self.interim.shutdown();
        let accurate = self
            .final_pass
            .as_ref()
            .map_or(Ok(()), Transcriber::shutdown);
        interim.and(accurate)
    }
}

/// One worker's start-up outcome, waited for until `deadline`.
fn outcome(
    started: &Started,
    mode: DecodeMode,
    deadline: Instant,
) -> Result<bool, TranscribeError> {
    match started.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(result) => result,
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(TranscribeError::WorkerGone),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(match mode {
            DecodeMode::Interim => TranscribeError::InterimStartupTimedOut,
            DecodeMode::Final => TranscribeError::FinalStartupTimedOut,
        }),
    }
}

fn timed_out(outcome: &Result<bool, TranscribeError>) -> bool {
    matches!(
        outcome,
        Err(TranscribeError::InterimStartupTimedOut | TranscribeError::FinalStartupTimedOut)
    )
}

/// Both outcomes as one: whether there is a final decoder, or the failure
/// (both, when both failed). The interim decoder is required.
fn pair(
    interim: Result<bool, TranscribeError>,
    final_outcome: Result<bool, TranscribeError>,
) -> Result<bool, TranscribeError> {
    let interim = match interim {
        Ok(true) => Ok(()),
        Ok(false) => Err(TranscribeError::InvalidConfig(
            "the interim decoder is required".to_owned(),
        )),
        Err(error) => Err(error),
    };
    match (interim, final_outcome) {
        (Ok(()), Ok(has_final)) => Ok(has_final),
        (Err(interim), Err(final_error)) => Err(TranscribeError::StartupFailures {
            failures: vec![interim, final_error],
        }),
        (Err(error), Ok(_)) | (Ok(()), Err(error)) => Err(error),
    }
}

#[cfg(test)]
#[path = "engine-tests.rs"]
mod tests;
