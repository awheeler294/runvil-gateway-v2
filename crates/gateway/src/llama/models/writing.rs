//! Which model server logs are being written now (S-21.5's `is_current`):
//! those of the model servers the Gateway started that have not exited,
//! loading or ready.

use std::path::PathBuf;
use std::sync::{Arc, PoisonError};

use super::Models;
use crate::llama::server::Server;

impl Models {
    /// The log files of the running model servers.
    pub(crate) fn writing_logs(&self) -> Vec<PathBuf> {
        let servers: Vec<Arc<Server>> = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(|entry| entry.server.clone())
            .collect();
        servers
            .iter()
            .filter(|server| server.exited().is_none())
            .filter_map(|server| server.output().path())
            .collect()
    }
}
