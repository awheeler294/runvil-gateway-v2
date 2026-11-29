//! The audio window an interim decode reads, and the interim transcript
//! snapshot split into finalized, agreed, and tentative parts with the
//! finalized range behind its finalized part. The window itself
//! (`InterimAudioWindow`, `Take::interim_window`) comes with the take in
//! milestone 20.8.

use crate::speech::engine::EnginePolicy;

/// Silence an interim window keeps after the last speech, 100 ms: long
/// enough for whisper to end a sentence with its punctuation.
pub(crate) const SPEECH_TAIL_SAMPLES: u64 = (EnginePolicy::SAMPLE_RATE / 10) as u64;

/// The count of final outcomes applied to the take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FinalizedRange {
    pub(crate) seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InterimSnapshot {
    transcript: String,
    finalized: String,
    agreed: String,
    tentative: String,
}

impl InterimSnapshot {
    pub(super) fn new(finalized: String, agreed: String, tentative: String) -> Self {
        let transcript = format!("{finalized}{agreed}{tentative}");
        Self {
            transcript,
            finalized,
            agreed,
            tentative,
        }
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.transcript.is_empty()
    }

    pub(crate) fn into_parts(self) -> (String, String, String, String) {
        (self.transcript, self.finalized, self.agreed, self.tentative)
    }
}
