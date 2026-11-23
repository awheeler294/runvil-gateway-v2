//! An apply cut short by a stop (S-2.9), dealt with at the next start,
//! before the settings file is read (S-1.1 step 4):
//!
//! - The staged file is still there and the apply had replaced
//!   `gateway.toml` (step b): the apply is finished. Its clean-up (step c)
//!   is done and the log says `finished an apply that was interrupted`.
//! - The staged file is there and step b had not happened: the store is
//!   put back from `gateway.secrets.toml.previous` when the apply had
//!   replaced it (step a), and the edit stays staged for Apply or Revert;
//!   when `.previous` was there, the log says `undid an apply that was
//!   interrupted; the edit is still staged`.
//! - `.previous` with no staged file (the stop came during step c): it is
//!   deleted.
//!
//! Whether step b had happened is read from `gateway.toml` matching the
//! staged file, as S-2.9 says, and, when keys were staged, from the store
//! already being the staged store (step a comes first). The second test is
//! needed because an edit that changes only keys leaves `gateway.toml` as
//! it was: on the file alone, a plain restart with such an edit staged
//! would look like a finished apply, and its keys would be lost. The
//! Gateway's own key is left out of that comparison (it is never staged,
//! [`super::write`]).
//!
//! Nothing here stops the start. When a file this needs cannot be read
//! (`gateway.toml`, the staged keys, the store), nothing is changed and a
//! warning says why; a file that cannot be put back or deleted is named in
//! a warning and left for the next start.

use std::fs;
use std::io;
use std::path::Path;

use crate::settings::stage::files;
use crate::settings::store::{OWN_KEY, Raw, Store};

/// What the start found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Recovered {
    /// No apply had been cut short.
    Nothing,
    /// An apply past step b was finished.
    Finished,
    /// An apply before step b was undone; the edit is still staged.
    Undone,
    /// A `.previous` left by step c was deleted.
    Cleaned,
}

/// Removes `path`, naming it in a warning when it cannot be.
fn remove(path: &Path) {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            tracing::warn!("cannot delete {}: {error}", path.display());
        }
        _ => {}
    }
}

/// `keys` without the Gateway's own key.
fn without_own(keys: &[Raw]) -> Vec<&Raw> {
    keys.iter().filter(|raw| raw.setting() != OWN_KEY).collect()
}

/// Deals with an apply of `settings_file` and `store` cut short, as the
/// module says.
pub(crate) fn at_start(settings_file: &Path, store: &Store) -> Recovered {
    let previous = store.previous_file();
    let had_previous = previous.exists();
    let next = files::next_file(settings_file);
    let staged = match fs::read(&next) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            files::drop_lone_base(settings_file);
            // Keys left by a stop in step c, after the staged file went.
            if let Err(why) = files::drop_stale(settings_file, store) {
                tracing::warn!("{why}");
            }
            if !had_previous {
                return Recovered::Nothing;
            }
            remove(&previous);
            tracing::warn!(
                "deleted {}, left by an apply that was interrupted while it cleaned up",
                previous.display()
            );
            return Recovered::Cleaned;
        }
        Err(error) => {
            tracing::warn!("cannot read {}: {error}", next.display());
            return Recovered::Nothing;
        }
    };
    // A file this needs that cannot be read: nothing is changed.
    let unknown = |why: String| {
        tracing::warn!(
            "cannot tell whether an apply was interrupted ({why}); the settings files are left as they are"
        );
        Recovered::Nothing
    };
    let on_disk = match fs::read(settings_file) {
        Ok(bytes) => bytes,
        Err(error) => {
            return unknown(format!(
                "{} cannot be read: {error}",
                settings_file.display()
            ));
        }
    };
    // The staged keys as the record names them; a keys file the record
    // does not name (a stop while staging) leaves everything as it is.
    let keys = match files::staged_edit(settings_file, store) {
        Ok(edit) => edit.and_then(|(_, keys)| keys),
        Err(why) => return unknown(why),
    };
    // Whether step a had finished, when keys were staged.
    let store_written = match (&keys, store.raw()) {
        (None, _) => None,
        (Some(keys), Ok(now)) => Some(without_own(&now) == without_own(keys)),
        (Some(_), Err(why)) => return unknown(why),
    };
    if on_disk == staged && store_written != Some(false) {
        remove(&store.next_file());
        remove(&next);
        files::drop_lone_base(settings_file);
        remove(&previous);
        tracing::warn!("finished an apply that was interrupted");
        return Recovered::Finished;
    }
    if !had_previous {
        return Recovered::Nothing;
    }
    if store_written == Some(true) {
        let put_back =
            fs::read(&previous).and_then(|bytes| Store::write_bytes(store.file(), &bytes));
        if let Err(error) = put_back {
            tracing::warn!(
                "cannot put {} back from {}: {error}; the next start tries again",
                store.file().display(),
                previous.display()
            );
            return Recovered::Nothing;
        }
    }
    remove(&previous);
    tracing::warn!("undid an apply that was interrupted; the edit is still staged");
    Recovered::Undone
}

#[cfg(test)]
#[path = "recover-tests.rs"]
mod tests;
