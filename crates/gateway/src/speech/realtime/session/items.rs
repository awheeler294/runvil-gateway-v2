//! Committing the input and the committed items' results. Ported from
//! Vinnie's `stt/api/src/realtime/session/items.rs`.

use super::state::{MAX_COMMITTED_ITEMS, Session, SessionError};
use crate::speech::realtime::item::{CommitReceipt, CommittedItem};
use crate::speech::realtime::result_mailbox::{ItemFailure, ItemResult, MailboxError};

impl Session {
    /// Commits the input (`input_audio_buffer.commit`). A refused commit
    /// leaves the input as it was, to commit again (S-23.10).
    pub(in crate::speech::realtime) fn commit(&mut self) -> Result<CommitReceipt, SessionError> {
        let input = self.input.as_ref().ok_or(SessionError::NoInput)?;
        input.validate_commit()?;
        let item_id = input.item_id().to_owned();
        if self.committed.len() == MAX_COMMITTED_ITEMS {
            return Err(SessionError::CommittedItemsAtCapacity);
        }
        self.retire_interim()?;
        let Some(input) = self.input.take() else {
            return Err(SessionError::NoInput);
        };
        let sealed = match input.seal() {
            Ok(sealed) => sealed,
            Err(failure) => {
                let (input, error) = *failure;
                self.input = Some(input);
                return Err(error.into());
            }
        };
        self.results.reserve_item(&item_id);
        let previous_item_id = self.previous_item_id.replace(item_id.clone());
        let (mut item, pending_failure) = CommittedItem::from_sealed(sealed, previous_item_id);
        let receipt = item.receipt();
        if let Some(failure) = pending_failure
            && let Some(terminal) = item.failed(ItemFailure::Precommit(failure.to_string()))
        {
            self.results.set_terminal(terminal)?;
        }
        self.committed.insert(item_id, item);
        Ok(receipt)
    }

    #[cfg(test)]
    pub(in crate::speech::realtime) fn committed_count(&self) -> usize {
        self.committed.len()
    }

    #[cfg(test)]
    pub(in crate::speech::realtime) fn finalizing_count(&self) -> usize {
        self.committed
            .values()
            .filter(|item| item.is_finalizing())
            .count()
    }

    #[cfg(test)]
    pub(in crate::speech::realtime) fn committed_prompt_and_guidance(
        &self,
        item_id: &str,
    ) -> Option<(&str, &[String])> {
        self.committed
            .get(item_id)
            .map(|item| (item.snapshot().prompt(), item.take().guidance()))
    }

    /// Ends an item with `transcript`, for tests.
    #[cfg(test)]
    pub(in crate::speech::realtime) fn finalize_completed(
        &mut self,
        item_id: &str,
        transcript: String,
    ) -> Result<(), SessionError> {
        let item = self
            .committed
            .get_mut(item_id)
            .ok_or(MailboxError::UnknownItem)?;
        let terminal = item
            .completed(transcript)
            .ok_or(MailboxError::TerminalAlreadySet)?;
        self.results.set_terminal(terminal)?;
        Ok(())
    }

    /// Ends an item as failed, for tests.
    #[cfg(test)]
    pub(in crate::speech::realtime) fn finalize_failed(
        &mut self,
        item_id: &str,
        message: String,
    ) -> Result<(), SessionError> {
        let item = self
            .committed
            .get_mut(item_id)
            .ok_or(MailboxError::UnknownItem)?;
        let terminal = item
            .failed(ItemFailure::Transcription(message))
            .ok_or(MailboxError::TerminalAlreadySet)?;
        self.results.set_terminal(terminal)?;
        Ok(())
    }

    /// Awaits the item `item_id`'s completion and holds its result.
    pub(in crate::speech::realtime) async fn finish_finalization(
        &mut self,
        item_id: &str,
    ) -> Result<(), SessionError> {
        let item = self
            .committed
            .get_mut(item_id)
            .ok_or(MailboxError::UnknownItem)?;
        let terminal = item.finish_finalization().await?;
        self.results.set_terminal(terminal)?;
        Ok(())
    }

    /// The results held, oldest first; their items are done.
    pub(in crate::speech::realtime) fn drain_results(&mut self) -> Vec<ItemResult> {
        let results = self.results.drain();
        for result in &results {
            self.committed.remove(result.item_id());
        }
        results
    }
}

#[cfg(test)]
#[path = "items-tests.rs"]
mod tests;
