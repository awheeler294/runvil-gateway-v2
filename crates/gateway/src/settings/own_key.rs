//! S-2.15: the Gateway's own key when `gateway.toml` has no
//! `[server] api_key` at all. The key saved before is used, so it stays the
//! same across restarts; with none, a random key of 64 lower-case
//! hexadecimal characters is made and saved encrypted ([`super::store`],
//! S-2.13) as `server.api_key`. It is never written to `gateway.toml`, and
//! a log line says what happened, never the key. A key written in the file
//! wins (S-2.2: it is used and this is never asked).
//!
//! A saved key that can no longer be read is replaced by a new one, saved,
//! with a warning (the owner's answer, OVERNIGHT-DECISIONS.md 358): Workshop
//! finds the key in `gateway.json` as always. When the new key cannot be
//! saved (the key file is damaged, S-2.13, or the store cannot be read), it
//! is used for this run only, with a warning saying why.

use std::path::Path;

use super::store::{OWN_KEY, Saved, Status, Store};
use super::{ApiKey, SettingsError, new_key};

/// Where the Gateway's own key came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Made {
    /// It was saved before and read now.
    Saved,
    /// It was made and saved now.
    New,
    /// The saved one could not be read (why); a new one was made and saved.
    Remade(String),
    /// It was made now but could not be saved (why): for this run only.
    ThisRunOnly(String),
}

impl Made {
    /// The log line for a key that came from here, with the store `file`;
    /// whether it is a warning.
    pub(crate) fn line(&self, file: &Path) -> (String, bool) {
        let file = file.display();
        match self {
            Self::Saved => (
                format!(
                    "the settings file has no [server] api_key, so the key the Gateway generated before is used, saved in {file}"
                ),
                false,
            ),
            Self::New => (
                format!(
                    "the settings file has no [server] api_key, so a key was generated and saved, encrypted, in {file}"
                ),
                false,
            ),
            Self::Remade(why) => (
                format!(
                    "the Gateway's own key saved in {file} cannot be read ({why}): a new key was made and saved; programs find it in gateway.json as always"
                ),
                true,
            ),
            Self::ThisRunOnly(why) => (
                format!(
                    "the settings file has no [server] api_key, and a generated key cannot be saved ({why}): a new key is used for this run only, so it changes at each start until this is fixed"
                ),
                true,
            ),
        }
    }
}

/// A new key, never saved: for runs that do not serve, and for tests.
pub(crate) fn unsaved_key() -> Result<ApiKey, SettingsError> {
    new_key().map(ApiKey)
}

/// The Gateway's own key from `store`, whose keys read at start are
/// `saved`, and where it came from.
pub(crate) fn resolve(store: &Store, saved: &Saved) -> Result<(ApiKey, Made), SettingsError> {
    let unreadable = match saved.status(OWN_KEY) {
        Some(Status::Set(secret)) if usable(secret.as_str()) => {
            return Ok((ApiKey(secret.as_str().to_owned()), Made::Saved));
        }
        Some(Status::Set(_)) => Some("it is empty or holds a line break".to_owned()),
        Some(Status::Reenter(why)) => Some(why.clone()),
        None => None,
    };
    let key = unsaved_key()?;
    let made = match (store.save(OWN_KEY, key.as_str()), unreadable) {
        (Err(why), _) => Made::ThisRunOnly(why),
        (Ok(()), Some(why)) => Made::Remade(why),
        (Ok(()), None) => Made::New,
    };
    Ok((key, made))
}

/// Whether the saved text `key` may be the Gateway's key (as S-2.4 checks a
/// key written in the file): not empty, no line break.
fn usable(key: &str) -> bool {
    !key.is_empty() && !key.contains(['\r', '\n'])
}

/// [`resolve`], with its log line written.
pub(crate) fn own_key(store: &Store, saved: &Saved) -> Result<ApiKey, SettingsError> {
    let (key, made) = resolve(store, saved)?;
    match made.line(store.file()) {
        (line, true) => tracing::warn!("{line}"),
        (line, false) => tracing::info!("{line}"),
    }
    Ok(key)
}

#[cfg(test)]
#[path = "own_key-tests.rs"]
mod tests;
