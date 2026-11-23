//! The Gateway's own Hugging Face token (S-2.2, S-2.25): one shared value
//! the Hugging Face routes, the download routes and the loads all read at
//! each request, swapped at apply so a token saved from the Settings page
//! is used from the next request to Hugging Face, without a restart. It is
//! never shown: its `Debug` gives no value.

use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};

/// The Gateway's own token, shared by every holder; `None` when there is
/// none.
#[derive(Clone, Default)]
pub(crate) struct OwnToken(Arc<RwLock<Option<String>>>);

impl OwnToken {
    /// A shared token holding `token`.
    pub(crate) fn new(token: Option<String>) -> Self {
        Self(Arc::new(RwLock::new(token)))
    }

    /// The token now.
    pub(crate) fn get(&self) -> Option<String> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Swaps in `token` for every holder.
    pub(crate) fn set(&self, token: Option<String>) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = token;
    }
}

impl fmt::Debug for OwnToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OwnToken(..)")
    }
}

#[cfg(test)]
#[path = "own_token-tests.rs"]
mod tests;
