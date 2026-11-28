//! `api-keys.toml` (S-3.16, E-1.17): reading it at start and writing it
//! whole through the safe writer (S-2.33). Each key is kept as its id,
//! name, SHA-256 hash, hint, scope, creation time, expiry and when it was
//! last used; a key written before scopes has none, and is `admin`.
//! Split from `named_keys.rs` to keep it under 500 lines.

use std::path::Path;

use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::{Entry, KeyScope, WriteError, rfc3339};
use crate::http::key::KeyId;
use crate::settings::store::hex_encode;

/// The file's opening comment.
const HEADER: &str = "# Named API keys (S-3.16), written by the Gateway: each key is kept only as\n\
                      # its SHA-256 hash. Create and revoke them from the Gateway, not here.\n\n";

/// One key as the file holds it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    id: String,
    name: String,
    sha256: String,
    hint: String,
    #[serde(default)]
    scope: Option<String>,
    created_at: String,
    #[serde(default)]
    expires_at: Option<String>,
    #[serde(default)]
    last_used_at: Option<String>,
}

/// The file.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    key: Vec<Written>,
}

/// The keys in the file at `path`; none when there is none.
pub(super) fn read(path: &Path) -> Result<Vec<Entry>, String> {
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
        .map(entry)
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

/// Writes `keys` as the whole file at `path`, making its folder when
/// `make_folder` (a save of when keys were last used never makes one: a
/// folder removed since is not made again in the background).
pub(super) fn write(path: &Path, keys: &[Entry], make_folder: bool) -> Result<(), WriteError> {
    let mut tables = toml_edit::ArrayOfTables::new();
    for entry in keys {
        tables.push(table(entry));
    }
    let mut file = toml_edit::DocumentMut::new();
    file.insert("key", toml_edit::Item::ArrayOfTables(tables));
    let failed = |error: std::io::Error| {
        WriteError(format!("{} could not be written: {error}", path.display()))
    };
    if let Some(folder) = path
        .parent()
        .filter(|folder| make_folder && !folder.as_os_str().is_empty())
    {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let bytes = format!("{HEADER}{file}");
    crate::settings::safe_write::replace_private(path, bytes.as_bytes()).map_err(failed)
}

/// `entry` as the file writes it: no `expires_at` for never, no
/// `last_used_at` for never used.
fn table(entry: &Entry) -> toml_edit::Table {
    let mut table = toml_edit::Table::new();
    table.insert("id", toml_edit::value(entry.id.as_str()));
    table.insert("name", toml_edit::value(entry.name.as_str()));
    table.insert("sha256", toml_edit::value(hex_encode(&entry.hash)));
    table.insert("hint", toml_edit::value(entry.hint.as_str()));
    table.insert("scope", toml_edit::value(entry.scope.name()));
    table.insert("created_at", toml_edit::value(rfc3339(entry.created_at)));
    if let Some(expires_at) = entry.expires_at {
        table.insert("expires_at", toml_edit::value(rfc3339(expires_at)));
    }
    if let Some(last_used_at) = entry.last_used_at {
        table.insert("last_used_at", toml_edit::value(rfc3339(last_used_at)));
    }
    table
}

/// The entry `written` gives, or why it cannot be one.
fn entry(written: Written) -> Result<Entry, String> {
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
    let scope = match written.scope.as_deref() {
        None => KeyScope::Admin,
        Some(text) => KeyScope::named(text).ok_or_else(|| {
            format!(
                "the key {}: its scope {text:?} is not read, stage or admin",
                written.id
            )
        })?,
    };
    Ok(Entry {
        id: KeyId(id),
        created_at: time(&written.created_at)?,
        expires_at: written.expires_at.as_deref().map(time).transpose()?,
        last_used_at: written.last_used_at.as_deref().map(time).transpose()?,
        scope,
        name: written.name,
        hash,
        hint: written.hint,
    })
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
