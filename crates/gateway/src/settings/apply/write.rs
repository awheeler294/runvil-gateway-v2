//! S-2.9 step 3: writing a staged edit, in an order that leaves a state the
//! next start can finish or undo wherever the Gateway stops
//! ([`super::recover`]):
//!
//! a. When keys changed: the store as it is (or a store with no keys, when
//!    there is none) is kept as `gateway.secrets.toml.previous`, then the
//!    staged store replaces `gateway.secrets.toml`, the Gateway's own key
//!    (S-2.15) taken from the store as it is, since it is never staged.
//! b. `gateway.toml` is replaced by the staged file, byte for byte, so the
//!    owner's comments and layout stay where the edit changes nothing
//!    (E-1.22; the staged file is made that way, part 26d).
//! c. The staged file, then the staged keys and `.previous`, are deleted
//!    (and the record of the file the edit was made from); while the staged
//!    file cannot be deleted, its keys and record stay with it.
//!
//! Every file is written whole through a temporary file renamed over the
//! old one (S-2.33). A failure in a or b puts back what that step
//! replaced, and the staged edit stays. A failure in c is only logged: the
//! edit is applied, and the next start finishes the clean-up.
//!
//! Before each operation a [`Point`] is handed to a hook, which says to go
//! on; tests use it to make that operation fail, or to stop there as a
//! stopped process would, without any clean-up.

use std::fs;
use std::io;
use std::path::Path;

use crate::settings::stage::files;
use crate::settings::store::{OWN_KEY, Raw, Store};

/// Each operation, named before it is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Point {
    /// Step a: writing `.previous`.
    Previous,
    /// Step a: replacing the store.
    Store,
    /// Step b: replacing `gateway.toml`.
    Settings,
    /// Step c: deleting the staged keys.
    StagedKeys,
    /// Step c: deleting the staged file.
    StagedFile,
    /// Step c: deleting `.previous`.
    PreviousGone,
}

impl Point {
    /// Every point, in the order they come.
    #[cfg(test)]
    pub(crate) const ALL: [Self; 6] = [
        Self::Previous,
        Self::Store,
        Self::Settings,
        Self::StagedFile,
        Self::StagedKeys,
        Self::PreviousGone,
    ];
}

/// What the hook says at a [`Point`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    /// Make the operation.
    Go,
    /// Tests: the operation fails.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "only tests make an operation fail")
    )]
    Fail,
    /// Tests: the process stops here, before the operation.
    #[cfg_attr(not(test), expect(dead_code, reason = "only tests stop an apply"))]
    Stop,
}

/// The hook of a real apply: always go on.
pub(crate) fn go(_: Point) -> Flow {
    Flow::Go
}

/// Why the files were not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failed {
    /// A write failed; why, with the file's path. What the step replaced
    /// was put back.
    NotWritten(String),
    /// Tests: the process stopped at a point.
    Stopped,
}

/// The staged edit to write.
pub(crate) struct Staged<'a> {
    /// `gateway.toml`.
    pub(crate) settings_file: &'a Path,
    /// The saved keys.
    pub(crate) store: &'a Store,
    /// The staged file's text.
    pub(crate) text: &'a str,
    /// The staged store, when the edit changes the keys.
    pub(crate) keys: Option<&'a [Raw]>,
}

/// Runs the operation at `point` through `hook`.
fn step(
    hook: &dyn Fn(Point) -> Flow,
    point: Point,
    operation: impl FnOnce() -> io::Result<()>,
) -> Result<io::Result<()>, Failed> {
    match hook(point) {
        Flow::Go => Ok(operation()),
        Flow::Fail => Ok(Err(io::Error::other(format!(
            "a test failure at {point:?}"
        )))),
        Flow::Stop => Err(Failed::Stopped),
    }
}

/// Removes `path`; there being none is fine.
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// `staged` with its Gateway's own key replaced by the one in `current`
/// (none when `current` has none): the own key is never staged, and may
/// have been made anew since (S-2.15).
fn with_own_key(staged: &[Raw], current: &[Raw]) -> Vec<Raw> {
    let own = current.iter().rev().find(|raw| raw.setting() == OWN_KEY);
    let place = staged.iter().position(|raw| raw.setting() == OWN_KEY);
    let mut keys: Vec<Raw> = staged
        .iter()
        .filter(|raw| raw.setting() != OWN_KEY)
        .cloned()
        .collect();
    if let Some(own) = own {
        keys.insert(place.unwrap_or(keys.len()).min(keys.len()), own.clone());
    }
    keys
}

/// Writes `staged` as the module says, asking `hook` before each
/// operation.
pub(crate) fn write(staged: &Staged<'_>, hook: &dyn Fn(Point) -> Flow) -> Result<(), Failed> {
    let store = staged.store;
    let previous = store.previous_file();
    let cannot = |path: &Path, error: io::Error| {
        Failed::NotWritten(format!("cannot write {}: {error}", path.display()))
    };
    // A `.previous` left by an earlier apply may be the only copy of the
    // keys before it: never written over (the apply deals with it first).
    if previous.exists() {
        return Err(Failed::NotWritten(format!(
            "{} is left from an earlier apply",
            previous.display()
        )));
    }
    let mut before = None;
    if let Some(keys) = staged.keys {
        let current = store
            .raw()
            .map_err(|why| Failed::NotWritten(format!("{why}; it is kept as it is")))?;
        let bytes = store
            .bytes_or_empty()
            .map_err(|error| cannot(store.file(), error))?;
        step(hook, Point::Previous, || {
            Store::write_bytes(&previous, &bytes)
        })?
        .map_err(|error| cannot(&previous, error))?;
        let keys = with_own_key(keys, &current);
        if let Err(error) = step(hook, Point::Store, || store.write_all(&keys))? {
            forget_previous(&previous);
            return Err(cannot(store.file(), error));
        }
        before = Some(bytes);
    }
    let text = staged.text.as_bytes();
    let settings_file = staged.settings_file;
    if let Err(error) = step(hook, Point::Settings, || {
        crate::settings::safe_write::replace(settings_file, text)
    })? {
        if let Some(bytes) = &before {
            match Store::write_bytes(store.file(), bytes) {
                Ok(()) => forget_previous(&previous),
                // `.previous` stays, so the next start puts it back.
                Err(back) => tracing::error!(
                    "cannot put {} back from {}: {back}",
                    store.file().display(),
                    previous.display()
                ),
            }
        }
        return Err(cannot(settings_file, error));
    }
    // The staged file goes first: while it stays, its keys file and record
    // stay with it, so it reads whole (applying it again changes nothing),
    // and the next start finishes it.
    let next = files::next_file(settings_file);
    let gone = match step(hook, Point::StagedFile, || remove(&next))? {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(
                "the settings edit is applied, but {} could not be deleted: {error}; the next start deletes it",
                next.display()
            );
            false
        }
    };
    let rest = [
        (Point::StagedKeys, store.next_file()),
        (Point::PreviousGone, previous),
    ];
    for (point, path) in rest
        .into_iter()
        .filter(|(point, _)| gone || *point == Point::PreviousGone)
    {
        if let Err(error) = step(hook, point, || remove(&path))? {
            tracing::warn!(
                "the settings edit is applied, but {} could not be deleted: {error}; the next start deletes it",
                path.display()
            );
        }
    }
    // The record of the file the edit was made from goes with it.
    files::drop_lone_base(settings_file);
    Ok(())
}

/// Deletes `.previous` after its step was undone; a failure is logged.
fn forget_previous(previous: &Path) {
    if let Err(error) = remove(previous) {
        tracing::warn!("cannot delete {}: {error}", previous.display());
    }
}

#[cfg(test)]
#[path = "write-tests.rs"]
mod tests;
