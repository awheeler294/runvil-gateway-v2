//! `gateway.toml.next.base`, the record of a staged edit (the conductor's
//! decisions, 13.5 and 13.6 reviews): for each staged settings file it
//! records, as an `[[edit]]`, a digest of that file (`staged`), of the
//! `gateway.toml` it was made from (`from`) and of the staged keys file
//! that goes with it (`keys`, or `"none"` when it has none). Staging writes
//! the keys file, then the record, then the staged file; the record keeps
//! the pair of the staged file still on disk too (at most two pairs), so a
//! stop anywhere leaves the older edit recorded. An apply or a review uses
//! a staged edit only when the keys file is exactly what its pair records
//! ([`super::staged_edit`]); else it is incomplete, and nothing is written
//! or deleted until it is reverted. Each pair also keeps who staged what
//! ([`Who`], E-1.15), after its digests; a pair written before this build
//! has none and still pairs as before.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::{bytes, next_file, pairing, remove};
use crate::settings::stage::review::by::Who;

/// What a pair records for "no staged keys file".
pub(crate) const NO_KEYS: &str = "none";

/// One `[[edit]]` of the record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pair {
    /// The staged settings file's digest.
    pub(crate) staged: String,
    /// The digest of the `gateway.toml` it was made from.
    pub(crate) from: String,
    /// The staged keys file's digest, or [`NO_KEYS`].
    pub(crate) keys: String,
    /// Who staged what (E-1.15); `None` in a record written before it
    /// was kept.
    pub(crate) who: Option<Who>,
}

/// `gateway.toml.next.base` beside the settings file `settings_file`.
pub(crate) fn base_file(settings_file: &Path) -> PathBuf {
    let mut name = settings_file
        .file_name()
        .map_or_else(OsString::new, OsString::from);
    name.push(".next.base");
    settings_file.with_file_name(name)
}

/// The digest of a staged keys file's `bytes`, or [`NO_KEYS`] for none.
pub(crate) fn keys_digest(bytes: Option<&[u8]>) -> String {
    use sha2::Digest as _;
    bytes.map_or_else(
        || NO_KEYS.to_owned(),
        |bytes| crate::settings::store::hex_encode(&sha2::Sha256::digest(bytes)),
    )
}

/// The text of the record for the staged file `text` made from `from`
/// with the keys file digest `keys`, staged as `who` says; then the pair
/// of the record `earlier` for the staged file there now (`current`), if
/// it has one.
pub(crate) fn base_text(
    (text, from, keys): (&str, &str, &str),
    who: Option<&Who>,
    earlier: Option<&[u8]>,
    current: Option<&[u8]>,
) -> String {
    let mut record =
        "# Which settings file the staged edit was made from. Written by the Gateway.\n".to_owned();
    let mut add = |pair: &Pair| {
        for (name, value) in [
            ("[[edit]]\nstaged", &pair.staged),
            ("from", &pair.from),
            ("keys", &pair.keys),
        ] {
            record.push_str(name);
            record.push_str(" = \"");
            record.push_str(value);
            record.push_str("\"\n");
        }
        if let Some(who) = &pair.who {
            record.push_str(&who.record());
        }
    };
    let staged = pairing(text);
    add(&Pair {
        staged: staged.clone(),
        from: pairing(from),
        keys: keys.to_owned(),
        who: who.cloned(),
    });
    let current = current.map(|bytes| keys_digest(Some(bytes)));
    let mut earlier = earlier.map_or_else(Vec::new, pairs).into_iter();
    // The staged file still there keeps its pair; staging that same file
    // again keeps the record as it was, so the revision does not move
    // (decision 392).
    let kept = match current {
        Some(current) if current != staged => earlier.find(|pair| pair.staged == current),
        Some(_) => earlier.find(|pair| pair.staged != staged),
        None => None,
    };
    if let Some(pair) = kept {
        add(&pair);
    }
    record
}

/// The pairs of the record `bytes`; empty when it is not valid TOML.
pub(crate) fn pairs(bytes: &[u8]) -> Vec<Pair> {
    let Some(table) = std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
    else {
        return Vec::new();
    };
    table
        .get("edit")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let table = item.as_table()?;
            let digest = |name: &str| table.get(name).and_then(toml::Value::as_str);
            Some(Pair {
                staged: digest("staged")?.to_owned(),
                from: digest("from")?.to_owned(),
                keys: digest("keys")?.to_owned(),
                who: Who::from_record(table),
            })
        })
        .collect()
}

/// The record's pair for the staged file `text`, `None` when there is no
/// record or none is for it; why, when the record cannot be read.
pub(crate) fn pair_for(settings_file: &Path, text: &str) -> Result<Option<Pair>, String> {
    let base = base_file(settings_file);
    let cannot = |why: String| format!("{} cannot be read: {why}", base.display());
    let Some(bytes) = bytes(&base).map_err(|error| cannot(error.to_string()))? else {
        return Ok(None);
    };
    std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .ok_or_else(|| cannot("it is not valid TOML".to_owned()))?;
    let staged = pairing(text);
    Ok(pairs(&bytes).into_iter().find(|pair| pair.staged == staged))
}

/// Whether the staged file `text` was made from the settings file's text
/// `now`, as its pair records; false when there is none. Why, when the
/// record cannot be read.
pub(crate) fn staged_from(settings_file: &Path, text: &str, now: &str) -> Result<bool, String> {
    Ok(pair_for(settings_file, text)?.is_some_and(|pair| pair.from == pairing(now)))
}

/// Who staged what in the staged file `text`, as its pair records; `None`
/// when there is no pair or it keeps none. Why, when the record cannot be
/// read.
pub(crate) fn who_for(settings_file: &Path, text: &str) -> Result<Option<Who>, String> {
    Ok(pair_for(settings_file, text)?.and_then(|pair| pair.who))
}

/// Deletes the record when no edit is staged; a failure is logged.
pub(crate) fn drop_lone_base(settings_file: &Path) {
    let base = base_file(settings_file);
    if next_file(settings_file).exists() {
        return;
    }
    if let Err(error) = remove(&base) {
        tracing::warn!("cannot delete {}: {error}", base.display());
    }
}
