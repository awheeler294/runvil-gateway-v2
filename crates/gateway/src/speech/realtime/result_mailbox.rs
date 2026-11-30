//! Each committed item's one final result, held until the session sends
//! it, in the order the results came. Ported from Vinnie's
//! `stt/api/src/realtime/result_mailbox.rs`.

use std::collections::{HashMap, VecDeque};

/// Why an item failed. The cause goes to the log only: the client gets
/// S-23.10's fixed text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum ItemFailure {
    /// The accurate pass over a finished stretch failed before the commit.
    Precommit(String),
    /// The item's transcription failed after the commit.
    Transcription(String),
}

/// An item's final result.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ItemResult {
    Completed {
        item_id: String,
        transcript: String,
        seconds: f64,
    },
    Failed {
        item_id: String,
        failure: ItemFailure,
    },
}

impl ItemResult {
    pub(super) fn item_id(&self) -> &str {
        match self {
            Self::Completed { item_id, .. } | Self::Failed { item_id, .. } => item_id,
        }
    }
}

/// A result for an item the mailbox does not hold, or a second one.
#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub(super) enum MailboxError {
    #[error("the committed item already reached a terminal outcome")]
    TerminalAlreadySet,
    #[error("the committed item is not active")]
    UnknownItem,
}

#[derive(Debug, Default)]
pub(super) struct ResultMailbox {
    slots: HashMap<String, Option<ItemResult>>,
    order: VecDeque<String>,
}

impl ResultMailbox {
    /// Makes room for the committed item `item_id`'s result.
    pub(super) fn reserve_item(&mut self, item_id: &str) {
        self.slots.insert(item_id.to_owned(), None);
    }

    /// Holds `result` for its item, refused for an unknown item or a
    /// second result.
    pub(super) fn set_terminal(&mut self, result: ItemResult) -> Result<(), MailboxError> {
        let item_id = result.item_id().to_owned();
        let slot = self
            .slots
            .get_mut(&item_id)
            .ok_or(MailboxError::UnknownItem)?;
        if slot.is_some() {
            return Err(MailboxError::TerminalAlreadySet);
        }
        *slot = Some(result);
        self.order.push_back(item_id);
        Ok(())
    }

    /// The results held, oldest first; their items leave the mailbox.
    pub(super) fn drain(&mut self) -> Vec<ItemResult> {
        let mut drained = Vec::new();
        while let Some(item_id) = self.order.pop_front() {
            if let Some(Some(result)) = self.slots.remove(&item_id) {
                drained.push(result);
            }
        }
        drained
    }
}
