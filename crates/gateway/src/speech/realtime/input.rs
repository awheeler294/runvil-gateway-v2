//! The audio not yet committed: its item id, the session's settings taken
//! at its first append, its audio and its take (S-23.7). Ported from
//! Vinnie's `stt/api/src/realtime/input.rs`.

use std::sync::Arc;

use crate::speech::audio::{AudioBuffer, AudioError};
use crate::speech::guidance::prompt_terms;
use crate::speech::runtime::Lease;
use crate::speech::take::{Take, TakeFailure};

/// The session's settings an input keeps from its first append, so a
/// later `session.update` changes only the next input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct InputSnapshot {
    prompt: String,
    hypothesis: bool,
}

impl InputSnapshot {
    pub(super) fn new(prompt: String, hypothesis: bool) -> Self {
        Self { prompt, hypothesis }
    }

    #[cfg(test)]
    pub(super) fn prompt(&self) -> &str {
        &self.prompt
    }

    /// Whether the session asked for the hypothesis event (S-23.1).
    pub(super) const fn include_hypothesis(&self) -> bool {
        self.hypothesis
    }
}

/// The terms every pass of a take is steered by: the `[stt] vocabulary`
/// first, so a glossary cut to whisper's room keeps it, then the
/// session prompt's terms (S-23.2).
fn guidance(engine: &Lease, snapshot: &InputSnapshot) -> Vec<String> {
    let mut guidance = engine.guidance().to_vec();
    guidance.extend(prompt_terms(&snapshot.prompt));
    guidance
}

#[derive(Debug)]
pub(super) struct UncommittedInput {
    item_id: String,
    snapshot: InputSnapshot,
    audio: AudioBuffer,
    take: Take,
}

/// An input whose last audio is in its take, ready to become an item.
#[derive(Debug)]
pub(super) struct SealedInput {
    pub(super) item_id: String,
    #[cfg(test)]
    pub(super) snapshot: InputSnapshot,
    pub(super) take: Take,
    pub(super) duration_seconds: f64,
}

impl UncommittedInput {
    /// The input a first append opens. A take whose detector does not open
    /// never starts; its failure waits for the next append and the commit.
    /// Blocks its thread (the take opens its detector): call it in
    /// `spawn_blocking`.
    pub(super) fn first_append(
        item_id: String,
        snapshot: InputSnapshot,
        engine: Lease,
        payload: &str,
    ) -> Result<Self, AudioError> {
        let mut audio = AudioBuffer::default();
        audio.append_base64(payload)?;
        let guidance = guidance(&engine, &snapshot);
        let take = Take::new(guidance.clone(), engine)
            .unwrap_or_else(|error| Take::failed(guidance, TakeFailure::Detector(error)));
        Self::from_audio_and_take(item_id, snapshot, audio, take)
    }

    /// [`Self::first_append`] for a take that hears speech with `detector`.
    #[cfg(test)]
    pub(super) fn first_append_detecting(
        item_id: String,
        snapshot: InputSnapshot,
        engine: Lease,
        payload: &str,
        detector: Box<dyn crate::speech::engine::SpeechDetector>,
    ) -> Result<Self, AudioError> {
        let mut audio = AudioBuffer::default();
        audio.append_base64(payload)?;
        let take = Take::with_detector(guidance(&engine, &snapshot), Some(engine), detector);
        Self::from_audio_and_take(item_id, snapshot, audio, take)
    }

    /// [`Self::first_append`] for a take that holds at most `limit` samples.
    #[cfg(test)]
    pub(super) fn first_append_with_pcm_limit(
        item_id: String,
        snapshot: InputSnapshot,
        engine: Lease,
        payload: &str,
        limit: usize,
    ) -> Result<Self, AudioError> {
        let mut audio = AudioBuffer::default();
        audio.append_base64(payload)?;
        let take = Take::with_pcm_limit(guidance(&engine, &snapshot), Some(engine), limit);
        Self::from_audio_and_take(item_id, snapshot, audio, take)
    }

    fn from_audio_and_take(
        item_id: String,
        snapshot: InputSnapshot,
        mut audio: AudioBuffer,
        take: Take,
    ) -> Result<Self, AudioError> {
        take.append(audio.take_resampled())?;
        take.submit_closed_segments();
        Ok(Self {
            item_id,
            snapshot,
            audio,
            take,
        })
    }

    /// Appends `payload`; a refused append changes nothing. Classifies the
    /// audio, so it blocks its thread for as long as that takes.
    pub(super) fn append_base64(&mut self, payload: &str) -> Result<(), AudioError> {
        let mut audio = self.audio.clone();
        audio.append_base64(payload)?;
        self.take.append(audio.take_resampled())?;
        self.audio = audio;
        self.take.submit_closed_segments();
        Ok(())
    }

    pub(super) fn item_id(&self) -> &str {
        &self.item_id
    }

    pub(super) const fn snapshot(&self) -> &InputSnapshot {
        &self.snapshot
    }

    pub(super) const fn take(&self) -> &Take {
        &self.take
    }

    #[cfg(test)]
    pub(super) const fn input_samples(&self) -> u64 {
        self.audio.input_samples
    }

    pub(super) fn pending_failure(&self) -> Option<Arc<TakeFailure>> {
        self.take.pending_failure()
    }

    #[cfg(test)]
    pub(super) fn record_pending_failure(&mut self, failure: TakeFailure) {
        self.take.record_failure(failure);
    }

    pub(super) fn validate_commit(&self) -> Result<(), AudioError> {
        self.audio.validate_commit()
    }

    /// Moves the last audio into the take; on a refusal the input comes
    /// back unchanged with the error.
    pub(super) fn seal(self) -> Result<SealedInput, Box<(Self, AudioError)>> {
        let mut audio = self.audio.clone();
        let committed = audio.commit_validated();
        let duration_seconds = committed.duration_seconds();
        if let Err(error) = self.take.append(committed.into_samples()) {
            return Err(Box::new((self, error)));
        }
        Ok(SealedInput {
            item_id: self.item_id,
            #[cfg(test)]
            snapshot: self.snapshot,
            take: self.take,
            duration_seconds,
        })
    }
}
