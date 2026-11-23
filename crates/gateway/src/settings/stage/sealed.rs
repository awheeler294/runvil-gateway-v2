//! How the new keys of a staging write are held (S-2.13): encrypted to be
//! written, or stand-ins for a dry run. Split from `stage.rs` to keep it
//! under 500 lines.

use super::{Refusal, secrets};
use crate::settings::store::{Raw, Store};

/// How the new keys of a staging write are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Keys {
    /// Encrypted, to be written (S-2.13).
    Sealed,
    /// Stand-ins for a dry run: nothing encrypted, no key file made.
    StandIn,
}

/// The staged store for `keys`, new keys held as `how` says (encrypted,
/// S-2.13); `None` when it is the store as applied (`applied`), so no
/// staged store is written. A store that cannot be read is kept as it is:
/// keys cannot be staged over it.
pub(super) fn keys_to_stage(
    store: &Store,
    keys: &[secrets::Key],
    applied: &Result<Vec<Raw>, String>,
    how: Keys,
) -> Result<Option<Vec<Raw>>, Refusal> {
    let unchanged = match applied {
        Ok(applied) => {
            keys.len() == applied.len()
                && keys
                    .iter()
                    .zip(applied)
                    .all(|(key, had)| matches!(key, secrets::Key::Kept(raw) if raw == had))
        }
        Err(_) => keys.is_empty(),
    };
    if unchanged {
        return Ok(None);
    }
    if let Err(why) = applied {
        return Err(Refusal::NotWritten(format!(
            "{why}; it is kept as it is, so keys cannot be staged until it can be read"
        )));
    }
    // A dry run makes no key file: a damaged one refuses it as sealing
    // would.
    let new = keys.iter().any(|key| matches!(key, secrets::Key::New(..)));
    if let (Keys::StandIn, true, Some(why)) = (how, new, store.key_problem()) {
        return Err(Refusal::NotWritten(why));
    }
    keys.iter()
        .enumerate()
        .map(|(index, key)| match (key, how) {
            (secrets::Key::Kept(raw), _) => Ok(raw.clone()),
            (secrets::Key::New(setting, typed), Keys::Sealed) => store.seal(setting, &typed.0),
            (secrets::Key::New(setting, _), Keys::StandIn) => {
                Ok(Raw::stand_in(setting, &format!("dry-run-{index}")))
            }
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
        .map_err(Refusal::NotWritten)
}
