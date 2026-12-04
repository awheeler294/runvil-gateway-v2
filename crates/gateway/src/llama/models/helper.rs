//! The default embedding helper's mark on the model states (S-10.13,
//! S-15.37): the Gateway adds it on first need and it is forgotten when
//! the Gateway stops. A marked model is no part of making room: it is
//! not counted, never unloaded to make room ([`super::room`]), and its
//! own load needs no room.

use super::Models;
use std::sync::PoisonError;

impl Models {
    /// Marks `name` as the helper, which runs with `layers` as its fixed
    /// `--n-gpu-layers` (S-15.37). The first mark stays.
    #[cfg(test)]
    pub(crate) fn mark_helper(&self, name: &str, layers: i64) {
        self.change(name, |entry| {
            if entry.helper.is_none() {
                entry.helper = Some(layers);
            }
        });
    }

    /// `name` is no longer the helper: its mark is gone and, like a removed
    /// entry (S-10.27), no new request finds it while those in progress go
    /// on (S-15.37, S-10.13).
    pub(crate) fn drop_helper(&self, name: &str) {
        self.change(name, |entry| {
            entry.helper = None;
            entry.replaced = true;
            entry.removed = true;
            entry.remembered = super::Kept::default();
        });
    }

    /// Whether `name` is a helper an apply replaced that is still going.
    pub(crate) fn is_replaced(&self, name: &str) -> bool {
        self.read(|entries| {
            entries
                .iter()
                .any(|entry| entry.name == name && entry.replaced && entry.removed)
        })
    }

    /// `name` stays in the list as an ordinary model: a configured entry
    /// of its name took the helper's place (S-15.37).
    pub(crate) fn unmark_helper(&self, name: &str) {
        self.change(name, |entry| entry.helper = None);
    }

    /// `name`'s fixed layers when it is the helper.
    pub(crate) fn helper_layers(&self, name: &str) -> Option<i64> {
        self.read(|entries| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .and_then(|entry| entry.helper)
        })
    }

    /// The helper's name, when one was added.
    pub(crate) fn helper_name(&self) -> Option<String> {
        self.read(|entries| {
            entries
                .iter()
                .find(|entry| entry.helper.is_some())
                .map(|entry| entry.name.clone())
        })
    }

    /// Adds the helper `name` once: the name of the helper there is, else
    /// `name` marked with `layers`. One step under the lock, so requests
    /// arriving together all get the same helper (S-15.37).
    pub(crate) fn add_helper_once(&self, name: &str, layers: i64) -> String {
        let mut entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = entries.iter().find(|entry| entry.helper.is_some()) {
            return entry.name.clone();
        }
        if entries
            .iter()
            .any(|entry| entry.name == name && entry.replaced && entry.removed)
        {
            // The helper of that name was just replaced and is still going.
            return name.to_owned();
        }
        if !entries.iter().any(|entry| entry.name == name) {
            entries.push(super::Entry::new(name.to_owned()));
        }
        let named = entries
            .iter_mut()
            .find(|entry| entry.name == name)
            .map_or_else(String::new, |entry| {
                entry.helper = Some(layers);
                entry.name.clone()
            });
        drop(entries);
        self.woken();
        named
    }
}
