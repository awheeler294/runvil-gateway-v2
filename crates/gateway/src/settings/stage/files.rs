//! The staged files beside the settings file (S-2.1): `gateway.toml.next`
//! and, when the edit changes the saved keys, `gateway.secrets.toml.next`
//! (the whole store as it will be after the apply, readable by its owner
//! only like the store, S-2.13). Each is written whole through a temporary
//! file renamed into place (S-2.33). Staging again replaces the earlier
//! staged edit; when it cannot be written, the earlier one is put back as
//! it was (S-2.7). Reverting deletes both (S-2.10).

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::settings::safe_write;
use crate::settings::store::{Raw, Store};

/// `gateway.toml.next` beside the settings file `settings_file`.
pub(crate) fn next_file(settings_file: &Path) -> PathBuf {
    let mut name = settings_file
        .file_name()
        .map_or_else(OsString::new, OsString::from);
    name.push(".next");
    settings_file.with_file_name(name)
}

/// The bytes of `path`, `None` when there is no file.
fn bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Removes `path`; there being none is fine.
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Stages `text` as the settings file `settings_file`, made from its text
/// `from` (recorded in [`base_file`]), and `keys` (when the edit changes
/// the saved keys) as `store`'s staged store; with no `keys`, an earlier
/// staged store is deleted. The staged files written, or why not (with the
/// file's path), the earlier staged edit put back.
pub(crate) fn write(
    settings_file: &Path,
    store: &Store,
    (text, from): (&str, &str),
    keys: Option<&[Raw]>,
) -> Result<Vec<PathBuf>, String> {
    let next = next_file(settings_file);
    let next_store = store.next_file();
    let base = base_file(settings_file);
    let cannot =
        |path: &Path, error: io::Error| format!("cannot write {}: {error}", path.display());
    let earlier = bytes(&next_store).map_err(|error| cannot(&next_store, error))?;
    let earlier_base = bytes(&base).map_err(|error| cannot(&base, error))?;
    let stored = match keys {
        Some(keys) => store.write_next(keys, &pairing(text)),
        None => remove(&next_store),
    };
    stored.map_err(|error| cannot(&next_store, error))?;
    let put_back = || {
        let back = match &earlier {
            Some(bytes) => store.restore_next(bytes),
            None => remove(&next_store),
        };
        if let Err(back) = back {
            tracing::warn!("cannot put {} back: {back}", next_store.display());
        }
        let back = match &earlier_base {
            Some(bytes) => safe_write::replace(&base, bytes),
            None => remove(&base),
        };
        if let Err(back) = back {
            tracing::warn!("cannot put {} back: {back}", base.display());
        }
    };
    if let Err(error) = safe_write::replace(&base, base_text(text, from).as_bytes()) {
        put_back();
        return Err(cannot(&base, error));
    }
    if let Err(error) = safe_write::replace(&next, text.as_bytes()) {
        put_back();
        return Err(cannot(&next, error));
    }
    let mut staged = vec![next];
    if keys.is_some() {
        staged.push(next_store);
    }
    Ok(staged)
}

/// Deletes the staged files of `settings_file` and `store`, with the record
/// of the file the edit was made from: the staged files deleted, or the
/// reason naming the files left (S-2.10).
pub(crate) fn revert(settings_file: &Path, store: &Store) -> Result<Vec<PathBuf>, String> {
    let mut deleted = Vec::new();
    let mut left = Vec::new();
    let base = base_file(settings_file);
    for path in [next_file(settings_file), store.next_file(), base.clone()] {
        match fs::remove_file(&path) {
            Ok(()) if path == base => {}
            Ok(()) => deleted.push(path),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => left.push(format!("{} ({error})", path.display())),
        }
    }
    if left.is_empty() {
        Ok(deleted)
    } else {
        Err(format!(
            "these staged files could not be deleted: {}",
            left.join(", ")
        ))
    }
}

/// The staged settings file's text, `None` when nothing is staged.
pub(crate) fn read_next(settings_file: &Path) -> Result<Option<String>, String> {
    let next = next_file(settings_file);
    match bytes(&next) {
        Ok(Some(bytes)) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| format!("{} is not UTF-8 text", next.display())),
        Ok(None) => Ok(None),
        Err(error) => Err(format!("{} cannot be read: {error}", next.display())),
    }
}

/// The digest that pairs a staged store with the staged settings file
/// `text`: SHA-256, as hexadecimal.
pub(crate) fn pairing(text: &str) -> String {
    use sha2::Digest as _;
    crate::settings::store::hex_encode(&sha2::Sha256::digest(text.as_bytes()))
}

/// The keys staged with the staged settings file of `settings_file`:
/// `None` when nothing is staged, no keys are, or the staged store does
/// not pair with the staged file (left by a stop between writing the two,
/// so it is stale and never used).
pub(crate) fn staged_keys(settings_file: &Path, store: &Store) -> Result<Option<Vec<Raw>>, String> {
    let Some(text) = read_next(settings_file)? else {
        return Ok(None);
    };
    Ok(match store.raw_next()? {
        Some((keys, Some(paired))) if paired == pairing(&text) => Some(keys),
        _ => None,
    })
}

/// Deletes a staged store that does not pair with a staged settings file
/// ([`staged_keys`]); why, with its path, when it cannot be. A staged
/// settings file or staged store that cannot be read is never taken for
/// stale: both are kept, and why is given.
pub(crate) fn drop_stale(settings_file: &Path, store: &Store) -> Result<(), String> {
    let next_store = store.next_file();
    if !next_store.exists() {
        return Ok(());
    }
    if next_file(settings_file).exists() && staged_keys(settings_file, store)?.is_some() {
        return Ok(());
    }
    tracing::warn!(
        "deleted the staged keys {}: they do not go with a staged settings edit",
        next_store.display()
    );
    remove(&next_store).map_err(|error| format!("cannot delete {}: {error}", next_store.display()))
}

/// `gateway.toml.next.base` beside the settings file `settings_file`: which
/// `gateway.toml` the staged edit was made from, so an apply never undoes a
/// hand edit made since (the conductor's decision, 13.5 review).
pub(crate) fn base_file(settings_file: &Path) -> PathBuf {
    let mut name = settings_file
        .file_name()
        .map_or_else(OsString::new, OsString::from);
    name.push(".next.base");
    settings_file.with_file_name(name)
}

/// The text of [`base_file`] for the staged file `text` made from the
/// settings file's text `from`: a digest of each.
fn base_text(text: &str, from: &str) -> String {
    format!(
        "# Which settings file the staged edit was made from. Written by the Gateway.\nstaged = \"{}\"\nfrom = \"{}\"\n",
        pairing(text),
        pairing(from)
    )
}

/// Whether the staged file `text` was made from the settings file's text
/// `now`, as [`base_file`] records; false when there is no record or it is
/// for another staged file. Why, when the record cannot be read.
pub(crate) fn staged_from(settings_file: &Path, text: &str, now: &str) -> Result<bool, String> {
    let base = base_file(settings_file);
    let cannot = |why: String| format!("{} cannot be read: {why}", base.display());
    let Some(bytes) = bytes(&base).map_err(|error| cannot(error.to_string()))? else {
        return Ok(false);
    };
    let table: toml::Table = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| cannot("it is not valid TOML".to_owned()))?;
    let digest = |name: &str| table.get(name).and_then(toml::Value::as_str);
    Ok(digest("staged") == Some(pairing(text).as_str())
        && digest("from") == Some(pairing(now).as_str()))
}

/// Deletes the record of [`base_file`] when no edit is staged; a failure is
/// logged.
pub(crate) fn drop_lone_base(settings_file: &Path) {
    let base = base_file(settings_file);
    if next_file(settings_file).exists() {
        return;
    }
    if let Err(error) = remove(&base) {
        tracing::warn!("cannot delete {}: {error}", base.display());
    }
}
