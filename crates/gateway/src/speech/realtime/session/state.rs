//! A session's state and its failures. Ported from Vinnie's
//! `stt/api/src/realtime/session/state.rs`.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::task::JoinHandle;

use crate::speech::audio::AudioError;
use crate::speech::engine::{DecodeOutput, TranscribeError};
use crate::speech::realtime::input::UncommittedInput;
use crate::speech::realtime::item::{CommittedItem, FinalizationError};
use crate::speech::realtime::registry::Registration;
use crate::speech::realtime::result_mailbox::{MailboxError, ResultMailbox};
use crate::speech::realtime::wire::{EffectiveSession, IdGenerator};
use crate::speech::runtime::Lease;
use crate::speech::take::{InterimSnapshot, TakeFailure};

/// Cancelled interim passes a session waits for before it refuses a
/// `clear` or `commit` with `audio_queue_lag` (Vinnie's measure,
/// decision 625, question 5).
pub(super) const CANCELLED_PASS_CAPACITY: usize = 8;
/// Committed items finishing at once (S-23.7).
pub(super) const MAX_COMMITTED_ITEMS: usize = 4;

pub(super) type InterimTask = JoinHandle<InterimTaskOutput>;

/// Which input an interim pass belongs to: a clear or commit moves on, so
/// a late result is dropped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::speech::realtime) struct InterimEpoch(pub(super) u64);

#[derive(Debug)]
pub(in crate::speech::realtime) enum InterimTaskOutput {
    /// A test's own interim text.
    #[cfg(test)]
    Fixture(InterimEpoch, String),
    /// A scheduled interim pass over `audio_start..audio_end`.
    Decode {
        epoch: InterimEpoch,
        item_id: String,
        segment_start: u64,
        audio_start: u64,
        audio_end: u64,
        transcript: Result<DecodeOutput, TranscribeError>,
    },
}

/// A session's failure; [`super::super::errors::session_error`] says
/// which `error` event it becomes.
#[derive(Debug, thiserror::Error)]
pub(in crate::speech::realtime) enum SessionError {
    #[error(transparent)]
    Audio(#[from] AudioError),
    #[error("the canceled interim task join capacity is reached")]
    CancelJoinAtCapacity,
    #[error("a canceled interim task failed while joining")]
    CanceledTaskFailed,
    #[error("an append's task failed")]
    AppendTaskFailed,
    #[error("there is no uncommitted input")]
    NoInput,
    #[error("the committed realtime item limit is reached")]
    CommittedItemsAtCapacity,
    #[error("transcription failed")]
    Inference(#[source] TranscribeError),
    #[error("{0}")]
    PendingPrecommitFailure(Arc<TakeFailure>),
    #[error(transparent)]
    Finalization(#[from] FinalizationError),
    #[error(transparent)]
    Mailbox(#[from] MailboxError),
}

#[derive(Debug)]
pub(in crate::speech::realtime) struct Session {
    pub(super) registration: Option<Registration>,
    pub(super) engine: Lease,
    pub(super) ids: IdGenerator,
    pub(super) effective: EffectiveSession,
    pub(super) input: Option<UncommittedInput>,
    pub(super) current_epoch: Option<InterimEpoch>,
    pub(super) next_epoch: u64,
    pub(super) interim_task: Option<InterimTask>,
    /// An interim tick found `interim_task` in flight, so the completion
    /// pass that reaps the task schedules in that tick's place.
    pub(super) missed_interim_tick: bool,
    /// End of the latest interim window submitted for decoding. Window ends
    /// only move forward, so a window ending no later holds no new speech.
    pub(super) last_interim_end: Option<u64>,
    pub(super) canceled_tasks: Vec<InterimTask>,
    pub(super) canceled_task_failed: bool,
    pub(super) committed: HashMap<String, CommittedItem>,
    pub(super) previous_item_id: Option<String>,
    pub(super) standard_interim_sent: String,
    pub(super) standard_interim_committed: String,
    pub(super) hypothesis_revision: u64,
    pub(super) last_hypothesis: Option<InterimSnapshot>,
    /// Final outcomes applied to the take when its latest update was composed.
    pub(super) shown_finalized_seq: u64,
    /// End of the latest accepted interim window, where an update for landed
    /// final outcomes reports its empty span.
    pub(super) hypothesis_window_end: u64,
    pub(super) results: ResultMailbox,
}

impl Session {
    /// A new session holding the place `registration`, on the runtime
    /// `engine`.
    pub(in crate::speech::realtime) fn new(registration: Registration, engine: Lease) -> Self {
        let mut ids = IdGenerator::default();
        let effective = EffectiveSession::new(ids.session());
        Self {
            registration: Some(registration),
            engine,
            ids,
            effective,
            input: None,
            current_epoch: None,
            next_epoch: 1,
            interim_task: None,
            missed_interim_tick: false,
            last_interim_end: None,
            canceled_tasks: Vec::with_capacity(CANCELLED_PASS_CAPACITY),
            canceled_task_failed: false,
            committed: HashMap::with_capacity(MAX_COMMITTED_ITEMS),
            previous_item_id: None,
            standard_interim_sent: String::new(),
            standard_interim_committed: String::new(),
            hypothesis_revision: 0,
            last_hypothesis: None,
            shown_finalized_seq: 0,
            hypothesis_window_end: 0,
            results: ResultMailbox::default(),
        }
    }
}
