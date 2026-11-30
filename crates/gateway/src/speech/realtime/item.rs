//! A committed item: its id, the item before it, its take (kept until the
//! item ends, since its accurate passes run in the take) and the task
//! completing its text (S-23.7). Ported from Vinnie's
//! `stt/api/src/realtime/item.rs`.

use std::sync::Arc;

use tokio::task::JoinHandle;

#[cfg(test)]
use super::input::InputSnapshot;
use super::input::SealedInput;
use super::result_mailbox::{ItemFailure, ItemResult};
use crate::speech::take::{Take, TakeFailure};

pub(super) type FinalizationTask = JoinHandle<Result<String, Arc<TakeFailure>>>;

/// A committed item's completion that could not be awaited.
#[derive(Debug, thiserror::Error)]
pub(super) enum FinalizationError {
    #[error("the committed item has no active finalization")]
    NotFinalizing,
    #[error("committed item finalization task failed")]
    Task(#[source] tokio::task::JoinError),
    #[error("the committed item already reached a terminal outcome")]
    TerminalAlreadySet,
}

/// The ids a commit gives: the new item's and the one before it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct CommitReceipt {
    pub(super) item_id: String,
    pub(super) previous_item_id: Option<String>,
}

#[derive(Debug)]
pub(super) struct CommittedItem {
    id: String,
    previous_item_id: Option<String>,
    #[cfg(test)]
    snapshot: InputSnapshot,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "kept until the item ends: its passes run in it")
    )]
    take: Take,
    duration_seconds: f64,
    finalization: Option<FinalizationTask>,
    terminal: bool,
}

impl CommittedItem {
    /// The item `sealed` becomes, and the failure its take already had
    /// (then nothing more is transcribed).
    pub(super) fn from_sealed(
        sealed: SealedInput,
        previous_item_id: Option<String>,
    ) -> (Self, Option<Arc<TakeFailure>>) {
        let pending_failure = sealed.take.pending_failure();
        let finalization = if pending_failure.is_none() {
            sealed.take.finalization().map(tokio::spawn)
        } else {
            None
        };
        let item = Self {
            id: sealed.item_id,
            previous_item_id,
            #[cfg(test)]
            snapshot: sealed.snapshot,
            take: sealed.take,
            duration_seconds: sealed.duration_seconds,
            finalization,
            terminal: false,
        };
        (item, pending_failure)
    }

    pub(super) fn receipt(&self) -> CommitReceipt {
        CommitReceipt {
            item_id: self.id.clone(),
            previous_item_id: self.previous_item_id.clone(),
        }
    }

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    #[cfg(test)]
    pub(super) const fn snapshot(&self) -> &InputSnapshot {
        &self.snapshot
    }

    #[cfg(test)]
    pub(super) const fn take(&self) -> &Take {
        &self.take
    }

    #[cfg(test)]
    pub(super) const fn is_finalizing(&self) -> bool {
        self.finalization.is_some()
    }

    pub(super) fn finalization_finished(&self) -> bool {
        self.finalization
            .as_ref()
            .is_some_and(JoinHandle::is_finished)
    }

    /// Awaits the completion and gives the item's result. Cancelling the
    /// wait leaves the task in place for the next one.
    pub(super) async fn finish_finalization(&mut self) -> Result<ItemResult, FinalizationError> {
        let task = self
            .finalization
            .as_mut()
            .ok_or(FinalizationError::NotFinalizing)?;
        let outcome = task.await.map_err(FinalizationError::Task)?;
        self.finalization = None;
        let result = match outcome {
            Ok(transcript) => self.completed(transcript),
            Err(failure) => self.failed(ItemFailure::Transcription(failure.to_string())),
        };
        result.ok_or(FinalizationError::TerminalAlreadySet)
    }

    pub(super) fn take_finalization(&mut self) -> Option<FinalizationTask> {
        self.finalization.take()
    }

    /// The completed result, once; `None` when the item already ended.
    pub(super) fn completed(&mut self, transcript: String) -> Option<ItemResult> {
        if std::mem::replace(&mut self.terminal, true) {
            return None;
        }
        Some(ItemResult::Completed {
            item_id: self.id.clone(),
            transcript,
            seconds: self.duration_seconds,
        })
    }

    /// The failed result, once; `None` when the item already ended.
    pub(super) fn failed(&mut self, failure: ItemFailure) -> Option<ItemResult> {
        if std::mem::replace(&mut self.terminal, true) {
            return None;
        }
        Some(ItemResult::Failed {
            item_id: self.id.clone(),
            failure,
        })
    }
}

impl Drop for CommittedItem {
    fn drop(&mut self) {
        if let Some(task) = &self.finalization {
            task.abort();
        }
    }
}
