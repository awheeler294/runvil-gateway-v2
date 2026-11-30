//! The `error` event each session failure becomes (S-23.10). Ported from
//! Vinnie's `stt/api/src/realtime/route-errors.rs`, with the answers
//! decided for the owner (decision 625): a commit with nothing recorded
//! gets `audio_too_short`, as S-23.10's row says; `audio_queue_lag` keeps
//! Vinnie's measure (8 cancelled interim passes still unfinished at a
//! clear or commit); a failure of the Gateway's own is the fixed
//! `internal_error`.

use super::session::SessionError;
use super::wire::ClientError;
use crate::speech::audio::AudioError;

/// The `error` event's `error` for `error`, answering the client event
/// `client_event_id`.
pub(super) fn session_error(error: &SessionError, client_event_id: Option<String>) -> ClientError {
    let request = |code, message: &str| {
        ClientError::request(code, message, Some("audio"), client_event_id.clone())
    };
    match error {
        SessionError::Audio(AudioError::InvalidBase64(_)) => {
            request("invalid_base64_audio", "Audio must be valid Base64")
        }
        SessionError::Audio(AudioError::AppendTooLarge { .. }) => request(
            "audio_append_too_large",
            "Decoded audio exceeds the 15 MiB append limit",
        ),
        SessionError::Audio(AudioError::IncompletePcm16Sample) => request(
            "invalid_pcm_audio",
            "PCM16 audio ends with an incomplete sample",
        ),
        SessionError::Audio(AudioError::BufferTooLong {
            maximum_seconds,
            retained_ms,
            requested_ms,
        }) => ClientError::overload(
            "too_much_unfinalized_audio",
            format!(
                "Unfinalized audio exceeds {maximum_seconds} seconds: {retained_ms} ms retained, {requested_ms} ms requested"
            ),
            Some("audio"),
            client_event_id,
        ),
        SessionError::Audio(AudioError::CommitTooShort { .. }) | SessionError::NoInput => request(
            "audio_too_short",
            "A commit requires at least 100 ms of audio",
        ),
        SessionError::CommittedItemsAtCapacity => ClientError::overload(
            "too_many_committed_items",
            "At most four committed items may finalize concurrently",
            None,
            client_event_id,
        ),
        SessionError::PendingPrecommitFailure(_) => request(
            "precommit_transcription_failed",
            "Further appends are rejected after accurate precommit failure",
        ),
        SessionError::CancelJoinAtCapacity => ClientError::overload(
            "audio_queue_lag",
            "Audio queue lag exceeds two seconds",
            Some("audio"),
            client_event_id,
        ),
        SessionError::CanceledTaskFailed
        | SessionError::AppendTaskFailed
        | SessionError::Inference(_)
        | SessionError::Finalization(_)
        | SessionError::Mailbox(_) => ClientError::internal(client_event_id),
    }
}

#[cfg(test)]
#[path = "errors-tests.rs"]
mod tests;
