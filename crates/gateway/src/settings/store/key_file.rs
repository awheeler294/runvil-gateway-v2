//! `<home>/.runvil/secret.key` (S-2.13): the 32-byte key that encrypts the
//! saved keys, kept as 64 lower-case hexadecimal characters (surrounding
//! spaces and line ends allowed). It is made the first time a key is saved
//! and none exists, written whole to a temporary file readable by its owner
//! only ([`super::owner_only`]) and linked into place, so it is never seen
//! half written and never replaces one that is there. A file that is there
//! but does not hold such a key is damaged: it is kept as it is, and
//! nothing is saved with it.

use std::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::path::Path;

use super::cipher::KEY_LEN;
use super::owner_only;
use crate::settings::safe_write;

/// The key file's name in the state folder.
pub(crate) const NAME: &str = "secret.key";

/// The encryption key. Never shown by `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Key(pub(super) [u8; KEY_LEN]);

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(<redacted>)")
    }
}

/// What the key file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KeyFile {
    /// There is none.
    Missing,
    /// It is there but does not hold 64 lower-case hexadecimal characters.
    Damaged,
    /// It could not be read; why.
    Unreadable(String),
    /// The key.
    Key(Key),
}

/// S-2.13's words for the damaged key file `path`.
pub(crate) fn damaged(path: &Path) -> String {
    format!(
        "{} is damaged (it should hold 64 hex characters)",
        path.display()
    )
}

/// Reads the key file `path`.
pub(crate) fn read(path: &Path) -> KeyFile {
    match fs::read(path) {
        Ok(bytes) => parse(&bytes).map_or(KeyFile::Damaged, KeyFile::Key),
        Err(error) if error.kind() == io::ErrorKind::NotFound => KeyFile::Missing,
        Err(error) => KeyFile::Unreadable(error.to_string()),
    }
}

/// The key in the text `bytes`: 64 lower-case hexadecimal characters with
/// only spaces, tabs and line ends around them.
fn parse(bytes: &[u8]) -> Option<Key> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.trim_matches([' ', '\t', '\r', '\n']);
    if text.len() != KEY_LEN * 2
        || !text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return None;
    }
    let decoded = super::hex_decode(text)?;
    Some(Key(decoded.try_into().ok()?))
}

/// Makes the key file `path` with the new key `key`, by way of the
/// temporary file `temp` (removed either way). When another file appeared
/// there first, that one is read and kept.
pub(crate) fn create(path: &Path, temp: &Path, key: &Key) -> io::Result<KeyFile> {
    let _ = fs::remove_file(temp);
    let written = write_owner_only(temp, super::hex_encode(&key.0).as_bytes())
        .and_then(|()| safe_write::link_new(temp, path));
    let _ = fs::remove_file(temp);
    if written? {
        Ok(KeyFile::Key(key.clone()))
    } else {
        Ok(read(path))
    }
}

/// Writes `bytes` and a line end to the new file `path`, readable by its
/// owner only from the start, and syncs.
fn write_owner_only(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = owner_only::create(path)?;
    file.write_all(bytes)?;
    file.write_all(b"\n")?;
    file.sync_all()
}
