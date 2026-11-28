//! Named API keys (S-3.16): the owner gives each program its own key, with
//! an expiry date, and revokes one without changing the others. Their
//! routes are [`routes`].
//!
//! A key is `rvgw-` followed by 48 lower-case hexadecimal digits (192
//! random bits from the operating system) and is shown only once, in the
//! answer that creates it. `<home>/.runvil/api-keys.toml` keeps each key
//! only as its SHA-256 hash, with its id (16 random hexadecimal digits;
//! names may repeat), name, hint (S-2.12), creation time and expiry; it is
//! written through the safe writer, readable by its owner only on Linux and
//! macOS (S-2.33). A presented key is hashed and compared in constant time
//! with every stored hash. Keys are created and revoked at once, not
//! staged: the list in memory changes only once the file is written, so a
//! failed write changes nothing. A file that cannot be read at start is
//! kept as it is: no named key works and creating or revoking one is
//! refused, so it is never overwritten.

pub(crate) mod routes;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use rand::TryRng as _;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use subtle::ConstantTimeEq as _;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::http::key::{KeyId, Named};
use crate::settings::store::hex_encode;

/// The file's name, in the state folder.
pub(crate) const FILE_NAME: &str = "api-keys.toml";

/// What every named key starts with.
pub(crate) const PREFIX: &str = "rvgw-";

/// How many random bytes a key holds (192 bits, 48 hexadecimal digits).
const KEY_BYTES: usize = 24;

/// How many random bytes an id holds (16 hexadecimal digits).
const ID_BYTES: usize = 8;

/// The file's opening comment.
const HEADER: &str = "# Named API keys (S-3.16), written by the Gateway: each key is kept only as\n\
                      # its SHA-256 hash. Create and revoke them from the Gateway, not here.\n\n";

/// One stored key.
#[derive(Clone)]
struct Entry {
    id: KeyId,
    name: String,
    hash: [u8; 32],
    hint: String,
    created_at: OffsetDateTime,
    expires_at: Option<OffsetDateTime>,
}

/// One key as the file holds it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    id: String,
    name: String,
    sha256: String,
    hint: String,
    created_at: String,
    #[serde(default)]
    expires_at: Option<String>,
}

/// The file.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    key: Vec<Written>,
}

/// One key as the list shows it: never the key or its hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "NamedKey")]
pub(crate) struct Row {
    /// The key's id, which revokes it.
    pub(crate) id: String,
    /// The name the owner gave it.
    pub(crate) name: String,
    /// Its first 3 characters, `…` and its last 4.
    pub(crate) hint: String,
    /// When it was made (RFC 3339).
    pub(crate) created_at: String,
    /// When it stops working (RFC 3339), or null for never.
    pub(crate) expires_at: Option<String>,
    /// Whether it has expired.
    pub(crate) expired: bool,
}

/// A key just made: shown once, never logged.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct NewKey(String);

impl NewKey {
    /// The key's text.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for NewKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NewKey(<redacted>)")
    }
}

/// A key just made, with its row.
#[derive(Debug, Clone)]
pub(crate) struct Created {
    /// Its row, as the list will show it.
    pub(crate) row: Row,
    /// The key itself.
    pub(crate) key: NewKey,
}

/// What revoking found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Revoked {
    /// The key is gone.
    Done,
    /// No key has that id.
    NotFound,
}

/// Why the file was not written (nothing changed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WriteError(pub(crate) String);

/// What is held: the keys, or why the file could not be read at start.
struct State {
    keys: Vec<Entry>,
    unreadable: Option<String>,
}

/// The named keys and their file.
pub(crate) struct NamedKeys {
    path: PathBuf,
    state: Mutex<State>,
}

impl fmt::Debug for NamedKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NamedKeys")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl NamedKeys {
    /// The keys in the file at `path`: none when there is no file; none,
    /// and writes refused, when it cannot be read (logged).
    pub(crate) fn load(path: PathBuf) -> Self {
        let state = match read(&path) {
            Ok(keys) => State {
                keys,
                unreadable: None,
            },
            Err(why) => {
                tracing::warn!("{why}: no named key works until the file is fixed or removed");
                State {
                    keys: Vec::new(),
                    unreadable: Some(why),
                }
            }
        };
        Self {
            path,
            state: Mutex::new(state),
        }
    }

    /// No keys and nowhere to write them, for unit tests.
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        Self {
            path: PathBuf::new(),
            state: Mutex::new(State {
                keys: Vec::new(),
                unreadable: None,
            }),
        }
    }

    /// What `presented` is now.
    pub(crate) fn judge(&self, presented: &[u8]) -> Named {
        self.judge_at(presented, OffsetDateTime::now_utc())
    }

    /// What `presented` is at `now`: its SHA-256 compared in constant time
    /// with every stored hash.
    pub(crate) fn judge_at(&self, presented: &[u8], now: OffsetDateTime) -> Named {
        let hash = sha256(presented);
        let state = self.state();
        let mut found = None;
        // Every stored hash is compared, whichever matches.
        for entry in &state.keys {
            if bool::from(entry.hash.ct_eq(&hash)) {
                found = Some(entry);
            }
        }
        match found {
            None => Named::Unknown,
            Some(entry) if entry.expired(now) => Named::Expired,
            Some(entry) => Named::Valid(entry.id),
        }
    }

    /// Every key's row now, oldest first.
    pub(crate) fn rows(&self) -> Vec<Row> {
        self.rows_at(OffsetDateTime::now_utc())
    }

    /// Every key's row at `now`, oldest first.
    pub(crate) fn rows_at(&self, now: OffsetDateTime) -> Vec<Row> {
        self.state()
            .keys
            .iter()
            .map(|entry| entry.row(now))
            .collect()
    }

    /// Makes a key named `name` that expires at `expires_at` (never for
    /// `None`), once the file holds it.
    pub(crate) fn create(
        &self,
        name: &str,
        expires_at: Option<OffsetDateTime>,
    ) -> Result<Created, WriteError> {
        let digits: [u8; KEY_BYTES] = random()?;
        let key = NewKey(format!("{PREFIX}{}", hex_encode(&digits)));
        let mut state = self.state();
        let id = loop {
            let text = hex_encode(&random::<ID_BYTES>()?);
            let mut id = [0u8; 16];
            id.copy_from_slice(text.as_bytes());
            if state.keys.iter().all(|entry| entry.id.0 != id) {
                break KeyId(id);
            }
        };
        let now = OffsetDateTime::now_utc();
        let entry = Entry {
            id,
            name: name.to_owned(),
            hash: sha256(key.as_str().as_bytes()),
            hint: hint(key.as_str()),
            created_at: now.replace_nanosecond(0).unwrap_or(now),
            expires_at,
        };
        let mut keys = state.keys.clone();
        keys.push(entry.clone());
        self.write(&state, &keys)?;
        state.keys = keys;
        Ok(Created {
            row: entry.row(now),
            key,
        })
    }

    /// Revokes the key with `id`, once the file no longer holds it.
    pub(crate) fn revoke(&self, id: &str) -> Result<Revoked, WriteError> {
        let mut state = self.state();
        let known = state.keys.iter().any(|entry| entry.id.as_str() == id);
        if !known && state.unreadable.is_none() {
            return Ok(Revoked::NotFound);
        }
        let keys: Vec<Entry> = state
            .keys
            .iter()
            .filter(|entry| entry.id.as_str() != id)
            .cloned()
            .collect();
        self.write(&state, &keys)?;
        state.keys = keys;
        Ok(Revoked::Done)
    }

    /// Writes `keys` as the whole file, unless it could not be read at
    /// start (`state`).
    fn write(&self, state: &State, keys: &[Entry]) -> Result<(), WriteError> {
        if let Some(why) = &state.unreadable {
            return Err(WriteError(format!(
                "{why}: fix or remove it, then restart the Gateway"
            )));
        }
        let mut tables = toml_edit::ArrayOfTables::new();
        for entry in keys {
            tables.push(entry.table());
        }
        let mut file = toml_edit::DocumentMut::new();
        file.insert("key", toml_edit::Item::ArrayOfTables(tables));
        let failed = |error: std::io::Error| {
            WriteError(format!(
                "{} could not be written: {error}",
                self.path.display()
            ))
        };
        if let Some(folder) = self
            .path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
        {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        let bytes = format!("{HEADER}{file}");
        crate::settings::safe_write::replace_private(&self.path, bytes.as_bytes()).map_err(failed)
    }

    /// The state, even after a panic elsewhere.
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The keys in the file at `path`; none when there is none.
fn read(path: &Path) -> Result<Vec<Entry>, String> {
    let unreadable = |why: String| format!("{} cannot be read: {why}", path.display());
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(unreadable(error.to_string())),
    };
    let file: File =
        toml::from_str(&text).map_err(|error| unreadable(error.message().to_owned()))?;
    let keys: Vec<Entry> = file
        .key
        .into_iter()
        .map(Entry::read)
        .collect::<Result<_, _>>()
        .map_err(unreadable)?;
    // Two keys with one id (a hand edit) cannot be told apart to revoke.
    for (at, entry) in keys.iter().enumerate() {
        if keys[..at].iter().any(|earlier| earlier.id == entry.id) {
            return Err(unreadable(format!(
                "two keys have the id {}",
                entry.id.as_str()
            )));
        }
    }
    Ok(keys)
}

impl Entry {
    /// Whether it has expired at `now`.
    fn expired(&self, now: OffsetDateTime) -> bool {
        self.expires_at.is_some_and(|expires_at| expires_at <= now)
    }

    /// Its row at `now`.
    fn row(&self, now: OffsetDateTime) -> Row {
        Row {
            id: self.id.as_str().to_owned(),
            name: self.name.clone(),
            hint: self.hint.clone(),
            created_at: rfc3339(self.created_at),
            expires_at: self.expires_at.map(rfc3339),
            expired: self.expired(now),
        }
    }

    /// It as the file writes it: no `expires_at` for never.
    fn table(&self) -> toml_edit::Table {
        let mut table = toml_edit::Table::new();
        table.insert("id", toml_edit::value(self.id.as_str()));
        table.insert("name", toml_edit::value(self.name.as_str()));
        table.insert("sha256", toml_edit::value(hex_encode(&self.hash)));
        table.insert("hint", toml_edit::value(self.hint.as_str()));
        table.insert("created_at", toml_edit::value(rfc3339(self.created_at)));
        if let Some(expires_at) = self.expires_at {
            table.insert("expires_at", toml_edit::value(rfc3339(expires_at)));
        }
        table
    }

    /// The entry `written` gives, or why it cannot be one.
    fn read(written: Written) -> Result<Self, String> {
        let id: [u8; 16] = written
            .id
            .as_bytes()
            .try_into()
            .ok()
            .filter(|id: &[u8; 16]| id.iter().all(u8::is_ascii_hexdigit))
            .ok_or_else(|| format!("the id {:?} is not 16 hexadecimal digits", written.id))?;
        let hash = decode_hash(&written.sha256)
            .ok_or_else(|| format!("the key {} has no SHA-256 hash", written.id))?;
        let time = |text: &str| {
            OffsetDateTime::parse(text, &Rfc3339)
                .map_err(|_| format!("the key {}: {text:?} is not an RFC 3339 time", written.id))
        };
        Ok(Self {
            id: KeyId(id),
            created_at: time(&written.created_at)?,
            expires_at: written.expires_at.as_deref().map(time).transpose()?,
            name: written.name,
            hash,
            hint: written.hint,
        })
    }
}

/// The 32 bytes that 64 hexadecimal digits give.
fn decode_hash(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut hash = [0u8; 32];
    for (at, pair) in bytes.chunks(2).enumerate() {
        let pair = std::str::from_utf8(pair).ok()?;
        *hash.get_mut(at)? = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(hash)
}

/// The key's hint (S-2.12).
fn hint(key: &str) -> String {
    crate::settings::view::secrets::hint(Some(key)).unwrap_or_default()
}

/// `time` as RFC 3339.
fn rfc3339(time: OffsetDateTime) -> String {
    time.format(&Rfc3339).unwrap_or_default()
}

/// `bytes` from the operating system's random source.
fn random<const N: usize>() -> Result<[u8; N], WriteError> {
    let mut bytes = [0u8; N];
    rand::rngs::SysRng
        .try_fill_bytes(&mut bytes)
        .map_err(|error| WriteError(format!("no random bytes: {error}")))?;
    Ok(bytes)
}

/// The SHA-256 of `bytes`.
fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[cfg(test)]
#[path = "named_keys-tests.rs"]
mod tests;
