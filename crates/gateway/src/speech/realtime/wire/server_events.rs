//! Building each server event (C-9.3). Ported from Vinnie's
//! `wire/server-events.rs`. A failed item has S-23.10's fixed text with no
//! cause, and a failed accurate pass before the commit gets
//! `precommit_transcription_failed`, as Workshop's own test files expect
//! (the conductor's rulings).

use super::server::{
    ConversationItem, DurationUsage, EffectiveSession, InputAudioContent, ItemError, ServerEvent,
};
use crate::speech::take::InterimSnapshot;

impl ServerEvent {
    pub(in crate::speech) fn session_created(event_id: String, session: EffectiveSession) -> Self {
        Self::SessionCreated { event_id, session }
    }

    pub(in crate::speech) fn session_updated(event_id: String, session: EffectiveSession) -> Self {
        Self::SessionUpdated { event_id, session }
    }

    pub(in crate::speech) fn input_cleared(event_id: String) -> Self {
        Self::InputCleared { event_id }
    }

    /// `input_audio_buffer.committed` and `conversation.item.created` for
    /// the new item `item_id`.
    pub(in crate::speech) fn committed(
        committed_event_id: String,
        created_event_id: String,
        item_id: String,
        previous_item_id: Option<String>,
    ) -> [Self; 2] {
        [
            Self::InputCommitted {
                event_id: committed_event_id,
                item_id: item_id.clone(),
                previous_item_id: previous_item_id.clone(),
            },
            Self::ItemCreated {
                event_id: created_event_id,
                previous_item_id,
                item: ConversationItem {
                    id: item_id,
                    r#type: "message",
                    status: "completed",
                    role: "user",
                    content: [InputAudioContent {
                        r#type: "input_audio",
                        transcript: (),
                    }],
                },
            },
        ]
    }

    pub(in crate::speech) fn transcription_delta(
        event_id: String,
        item_id: String,
        delta: String,
    ) -> Self {
        Self::TranscriptionDelta {
            event_id,
            item_id,
            content_index: 0,
            delta,
        }
    }

    /// The hypothesis event (sent only when the session asked for it,
    /// S-23.1); its audio span is `[audio_start_ms, audio_end_ms)`.
    pub(in crate::speech) fn hypothesis(
        event_id: String,
        item_id: String,
        revision: u64,
        snapshot: InterimSnapshot,
        audio_start_ms: u64,
        audio_end_ms: u64,
    ) -> Self {
        let (transcript, finalized, agreed, tentative) = snapshot.into_parts();
        Self::TranscriptionHypothesis {
            event_id,
            item_id,
            content_index: 0,
            revision,
            transcript,
            finalized,
            agreed,
            tentative,
            audio_start_ms,
            audio_end_ms,
        }
    }

    /// An item's finished text, for `seconds` of its audio.
    pub(in crate::speech) fn transcription_completed(
        event_id: String,
        item_id: String,
        transcript: String,
        seconds: f64,
    ) -> Self {
        Self::TranscriptionCompleted {
            event_id,
            item_id,
            content_index: 0,
            transcript,
            usage: DurationUsage {
                r#type: "duration",
                seconds,
            },
        }
    }

    /// An item whose transcription failed (S-23.10).
    pub(in crate::speech) fn transcription_failed(event_id: String, item_id: String) -> Self {
        Self::failed(
            event_id,
            item_id,
            "transcription_failed",
            "Authoritative transcription failed",
            Some("audio"),
        )
    }

    /// An item whose accurate pass over a finished stretch failed before
    /// the commit.
    pub(in crate::speech) fn precommit_failed(event_id: String, item_id: String) -> Self {
        Self::failed(
            event_id,
            item_id,
            "precommit_transcription_failed",
            "Accurate precommit transcription failed",
            None,
        )
    }

    fn failed(
        event_id: String,
        item_id: String,
        code: &'static str,
        message: &'static str,
        param: Option<&'static str>,
    ) -> Self {
        Self::TranscriptionFailed {
            event_id,
            item_id,
            content_index: 0,
            error: ItemError {
                r#type: "server_error",
                code,
                message,
                param,
            },
        }
    }
}
