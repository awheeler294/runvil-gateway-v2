//! The saved keys of a staged edit (S-2.7, S-2.13): `gateway.secrets.toml.next`
//! beside the store holds the whole store as it will be after the apply
//! (S-2.9 a), in the store's own format. Entries are copied as they are,
//! readable or not, and never decrypted here; a key typed in a staged edit
//! is encrypted the moment it is staged ([`Store::seal`]). The file is
//! written like the store: whole, through a temporary file readable by its
//! owner only from the start, then renamed into place (S-2.33).

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::Store;
use super::entries::{self, Entry};
use crate::settings::safe_write;

/// One saved key as written in a store file. Its encrypted value is never
/// shown by `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Raw(Entry);

impl Raw {
    /// The setting it belongs to.
    pub(crate) fn setting(&self) -> &str {
        &self.0.setting
    }

    /// A text that differs whenever the saved value was written again (its
    /// nonce), never the value; for telling two saves apart.
    pub(crate) fn mark(&self) -> String {
        self.0.nonce.clone().unwrap_or_default()
    }

    /// A stand-in for a key a dry run would save for `setting` (E-1.4):
    /// nothing is encrypted and no key file is made; its `mark` tells it
    /// apart from every saved key. Never written.
    pub(crate) fn stand_in(setting: &str, mark: &str) -> Self {
        Self(Entry {
            setting: setting.to_owned(),
            version: None,
            nonce: Some(mark.to_owned()),
            sealed: None,
            saved: None,
        })
    }
}

impl fmt::Debug for Raw {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Raw({})", self.0.setting)
    }
}

/// A store file's entries, and the staged settings file it was staged with
/// (`paired`, for the staged store only).
pub(crate) type Read = (Vec<Raw>, Option<String>);

/// The entries of the store file `path`; `None` when there is none. Why,
/// with its path, when it cannot be read.
fn read(path: &Path) -> Result<Option<Read>, String> {
    let cannot = |why: String| format!("{} cannot be read ({why})", path.display());
    match fs::read_to_string(path) {
        Ok(text) => {
            let list = entries::parse(&text).map_err(cannot)?;
            let paired = toml::from_str::<toml::Table>(&text)
                .ok()
                .and_then(|table| table.get(PAIRED)?.as_str().map(str::to_owned));
            Ok(Some((list.into_iter().map(Raw).collect(), paired)))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{} cannot be read: {error}", path.display())),
    }
}

/// The staged store's own key naming the staged settings file it goes
/// with: a digest of that file's text, so keys staged with another edit
/// (a stop between writing the two files) are never taken for this one's.
const PAIRED: &str = "paired";

impl Store {
    /// `gateway.secrets.toml.next`, the saved keys of the staged edit.
    pub(crate) fn next_file(&self) -> PathBuf {
        let mut name = self
            .file
            .file_name()
            .map_or_else(OsString::new, OsString::from);
        name.push(".next");
        self.file.with_file_name(name)
    }

    /// Every key of the staged store, read as [`Store::read`] reads the
    /// store (S-2.14): how the keys will read once the edit is applied.
    pub(crate) fn read_next(&self) -> super::Saved {
        Self::new(self.next_file(), self.key_file.clone()).read()
    }

    /// The entries of the store as applied; none when there is no store.
    pub(crate) fn raw(&self) -> Result<Vec<Raw>, String> {
        read(&self.file).map(|read| read.map_or_else(Vec::new, |(list, _)| list))
    }

    /// The entries of the staged store, with the digest of the staged
    /// settings file it was staged with; `None` when there is none.
    pub(crate) fn raw_next(&self) -> Result<Option<Read>, String> {
        read(&self.next_file())
    }

    /// `value` as the key of `setting`, encrypted under a fresh nonce
    /// (S-2.13); the key file is made when there is none. Why, with the key
    /// file's path, when it cannot be: the key file is damaged or cannot be
    /// read.
    pub(crate) fn seal(&self, setting: &str, value: &str) -> Result<Raw, String> {
        self.sealed(setting, value).map(Raw)
    }

    /// Writes `keys` as the whole staged store, readable by its owner
    /// only, going with the staged settings file whose digest is `paired`.
    pub(crate) fn write_next(&self, keys: &[Raw], paired: &str) -> io::Result<()> {
        let entries: Vec<Entry> = keys.iter().map(|raw| raw.0.clone()).collect();
        let text = format!(
            "{PAIRED} = {}
{}",
            crate::settings::profiles::toml_string(paired),
            entries::render(&entries)
        );
        safe_write::replace_private(&self.next_file(), text.as_bytes())
    }

    /// Puts `bytes` back as the staged store, readable by its owner only.
    pub(crate) fn restore_next(&self, bytes: &[u8]) -> io::Result<()> {
        safe_write::replace_private(&self.next_file(), bytes)
    }

    /// `gateway.secrets.toml.previous`, the store as it was, kept only
    /// while an apply is writing (S-2.9 a).
    pub(crate) fn previous_file(&self) -> PathBuf {
        let mut name = self
            .file
            .file_name()
            .map_or_else(OsString::new, OsString::from);
        name.push(".previous");
        self.file.with_file_name(name)
    }

    /// The store's bytes as they are, or the text of a store with no keys
    /// when there is none: what `.previous` keeps.
    pub(crate) fn bytes_or_empty(&self) -> io::Result<Vec<u8>> {
        match fs::read(&self.file) {
            Ok(bytes) => Ok(bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Ok(entries::render(&[]).into_bytes())
            }
            Err(error) => Err(error),
        }
    }

    /// Writes `keys` as the whole store, readable by its owner only.
    pub(crate) fn write_all(&self, keys: &[Raw]) -> io::Result<()> {
        let entries: Vec<Entry> = keys.iter().map(|raw| raw.0.clone()).collect();
        safe_write::replace_private(&self.file, entries::render(&entries).as_bytes())
    }

    /// Writes `bytes` as the whole store at `path` (the store or its
    /// `.previous` copy), readable by its owner only.
    pub(crate) fn write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
        safe_write::replace_private(path, bytes)
    }

    /// Why keys cannot be saved with the key file now: it is damaged
    /// (S-2.13's message) or cannot be read. `None` when it can be used or
    /// is missing (keys saved then read as "must be entered again", S-2.14).
    pub(crate) fn key_problem(&self) -> Option<String> {
        match super::key_file::read(&self.key_file) {
            super::key_file::KeyFile::Damaged => Some(super::key_file::damaged(&self.key_file)),
            super::key_file::KeyFile::Unreadable(why) => Some(format!(
                "the key file {} cannot be read: {why}",
                self.key_file.display()
            )),
            _ => None,
        }
    }
}
