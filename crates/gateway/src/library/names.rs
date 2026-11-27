//! The library's order of every local model it knows (S-9.7), as the model
//! list and requests use it without reading the disk (S-9.1, S-9.10,
//! decision 505).

use std::sync::PoisonError;

use super::Library;

impl Library {
    /// The names of every local model the library knows, in its order: the
    /// `[[local_model]]` entries in effect, in the file's order, then the
    /// models found on disk in the last list read (none before the first
    /// look). Nothing is read from disk.
    pub(crate) fn order(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .local_models()
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        let last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        for known in last.iter().flatten() {
            if known.added_by != "config" && !names.contains(&known.name) {
                names.push(known.name.clone());
            }
        }
        names
    }
}

#[cfg(test)]
#[path = "names-tests.rs"]
mod tests;
