//! The session's settings and the server events, written with exactly the
//! keys C-9.3 lists (Workshop's decoder drops an event with a missing or
//! an extra key). Ported from Vinnie's `wire/server.rs`, without reading
//! events back.

use serde::Serialize;

use super::vocabulary::{
    AUDIO_RATE, AUDIO_TYPE, HYPOTHESIS_INCLUDE, MODEL, SESSION_OBJECT, SESSION_TYPE, SessionPatch,
};

/// A session's settings in effect, as `session.created` and
/// `session.updated` carry them.
#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub(in crate::speech) struct EffectiveSession {
    id: String,
    object: &'static str,
    r#type: &'static str,
    audio: EffectiveAudio,
    include: Vec<&'static str>,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
struct EffectiveAudio {
    input: EffectiveInput,
}

/// `noise_reduction` and `turn_detection` are always `null` (`()`).
#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
struct EffectiveInput {
    format: AudioFormat,
    noise_reduction: (),
    transcription: EffectiveTranscription,
    turn_detection: (),
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
struct AudioFormat {
    r#type: &'static str,
    rate: u32,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
struct EffectiveTranscription {
    model: &'static str,
    prompt: String,
}

impl EffectiveSession {
    /// A new session `id`: no prompt, no hypothesis event.
    pub(in crate::speech) fn new(id: String) -> Self {
        Self {
            id,
            object: SESSION_OBJECT,
            r#type: SESSION_TYPE,
            audio: EffectiveAudio {
                input: EffectiveInput {
                    format: AudioFormat {
                        r#type: AUDIO_TYPE,
                        rate: AUDIO_RATE,
                    },
                    noise_reduction: (),
                    transcription: EffectiveTranscription {
                        model: MODEL,
                        prompt: String::new(),
                    },
                    turn_detection: (),
                },
            },
            include: Vec::new(),
        }
    }

    /// Applies a `session.update` that was read whole.
    pub(in crate::speech) fn apply(&mut self, patch: SessionPatch) {
        if let Some(prompt) = patch.prompt {
            self.audio.input.transcription.prompt = prompt;
        }
        if let Some(hypothesis) = patch.hypothesis {
            self.include = if hypothesis {
                vec![HYPOTHESIS_INCLUDE]
            } else {
                Vec::new()
            };
        }
    }

    /// The transcription prompt.
    pub(in crate::speech) fn prompt(&self) -> &str {
        &self.audio.input.transcription.prompt
    }

    /// Whether the session asked for the hypothesis event (S-23.1).
    pub(in crate::speech) fn hypothesis(&self) -> bool {
        !self.include.is_empty()
    }
}

/// A server event (C-9.3); `content_index` is always 0.
#[derive(Debug, Serialize)]
#[serde(tag = "type")]
pub(in crate::speech) enum ServerEvent {
    #[serde(rename = "session.created")]
    SessionCreated {
        event_id: String,
        session: EffectiveSession,
    },
    #[serde(rename = "session.updated")]
    SessionUpdated {
        event_id: String,
        session: EffectiveSession,
    },
    #[serde(rename = "input_audio_buffer.committed")]
    InputCommitted {
        event_id: String,
        item_id: String,
        previous_item_id: Option<String>,
    },
    #[serde(rename = "input_audio_buffer.cleared")]
    InputCleared { event_id: String },
    #[serde(rename = "conversation.item.created")]
    ItemCreated {
        event_id: String,
        previous_item_id: Option<String>,
        item: ConversationItem,
    },
    #[serde(rename = "conversation.item.input_audio_transcription.delta")]
    TranscriptionDelta {
        event_id: String,
        item_id: String,
        content_index: u8,
        delta: String,
    },
    #[serde(rename = "conversation.item.input_audio_transcription.completed")]
    TranscriptionCompleted {
        event_id: String,
        item_id: String,
        content_index: u8,
        transcript: String,
        usage: DurationUsage,
    },
    #[serde(rename = "conversation.item.input_audio_transcription.failed")]
    TranscriptionFailed {
        event_id: String,
        item_id: String,
        content_index: u8,
        error: ItemError,
    },
    #[serde(rename = "conversation.item.input_audio_transcription.hypothesis")]
    TranscriptionHypothesis {
        event_id: String,
        item_id: String,
        content_index: u8,
        revision: u64,
        transcript: String,
        finalized: String,
        agreed: String,
        tentative: String,
        audio_start_ms: u64,
        audio_end_ms: u64,
    },
}

/// The item a commit creates: a user message of one audio part whose
/// transcript is `null`.
#[derive(Debug, Serialize)]
pub(in crate::speech) struct ConversationItem {
    pub(super) id: String,
    pub(super) r#type: &'static str,
    pub(super) status: &'static str,
    pub(super) role: &'static str,
    pub(super) content: [InputAudioContent; 1],
}

#[derive(Debug, Serialize)]
pub(in crate::speech) struct InputAudioContent {
    pub(super) r#type: &'static str,
    pub(super) transcript: (),
}

#[derive(Debug, Serialize)]
pub(in crate::speech) struct DurationUsage {
    pub(super) r#type: &'static str,
    pub(super) seconds: f64,
}

/// The `error` of a `failed` event: never an `event_id`; `param` may be
/// `null`.
#[derive(Debug, Serialize)]
pub(in crate::speech) struct ItemError {
    pub(super) r#type: &'static str,
    pub(super) code: &'static str,
    pub(super) message: &'static str,
    pub(super) param: Option<&'static str>,
}

#[cfg(test)]
#[path = "server-tests.rs"]
mod tests;
