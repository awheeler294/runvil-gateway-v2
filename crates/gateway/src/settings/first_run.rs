//! The first-run files (C-12.1): `gateway.toml` with a fresh key, and the
//! profile selection beside it, each written so it is never seen half
//! written and never replaces a file that is there.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;

use rand::TryRng as _;

use super::{
    DEFAULT_BIND, FIRST_RUN_CONTEXT, FIRST_RUN_MEMORY_FORMAT, FIRST_RUN_MODEL, PROFILE,
    SettingsError,
};

/// Writes the first-run file at `path` so it is never seen half written
/// and never replaces one that exists: the text goes to `temp` (any
/// leftover there is replaced), is synced, then is linked in as `path`,
/// which fails if `path` exists. `temp` is removed either way. Says whether
/// it was written (`false`: another file appeared first).
pub(super) fn create_first_run(path: &Path, temp: &Path) -> Result<bool, SettingsError> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|source| SettingsError::Folder {
            path: folder.to_path_buf(),
            source,
        })?;
    }
    let text = first_run_text(&new_key()?);
    create_new(path, temp, &text).map_err(|source| SettingsError::Write {
        path: path.to_path_buf(),
        source,
    })
}

/// Writes `text` as the new file `path` so it is never seen half written
/// and never replaces one that exists, by way of `temp` (any leftover there
/// is replaced; it is removed either way). Says whether it was written
/// (`false`: a file was there first).
pub(crate) fn create_new(path: &Path, temp: &Path, text: &str) -> io::Result<bool> {
    let written = write_synced(temp, text.as_bytes()).and_then(|()| fs::hard_link(temp, path));
    let _ = fs::remove_file(temp);
    match written {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

/// The first-run saved profile selection (C-12.1, C-12.2): the profile
/// [`PROFILE`].
pub(crate) fn first_run_state_text() -> String {
    format!("active_profile = \"{PROFILE}\"\n")
}

/// Writes `bytes` to `path`, replacing any file there, and syncs.
pub(super) fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// A fresh key: 64 lower-case hexadecimal characters from 32 random bytes
/// of the operating system's random source (S-2.15).
pub(crate) fn new_key() -> Result<String, SettingsError> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0u8; 32];
    rand::rngs::SysRng
        .try_fill_bytes(&mut bytes)
        .map_err(|error| SettingsError::Random(error.to_string()))?;
    Ok(bytes
        .iter()
        .flat_map(|byte| [HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 0x0f)]])
        .map(char::from)
        .collect())
}

/// The first-run file's text for `key`: only the contract's settings, in
/// the spec's section order (S-2.1).
pub(crate) fn first_run_text(key: &str) -> String {
    format!(
        "config-version = 0\n\
         \n\
         [server]\n\
         bind = \"{DEFAULT_BIND}\"\n\
         api_key = \"{key}\"\n\
         trust_loopback = true\n\
         \n\
         [[local_model]]\n\
         name = \"{FIRST_RUN_MODEL}\"\n\
         source = \"{FIRST_RUN_MODEL}\"\n\
         context = {FIRST_RUN_CONTEXT}\n\
         cache_type_k = \"{FIRST_RUN_MEMORY_FORMAT}\"\n\
         cache_type_v = \"{FIRST_RUN_MEMORY_FORMAT}\"\n\
         \n\
         [[profile]]\n\
         name = \"{PROFILE}\"\n\
         models = [\"{FIRST_RUN_MODEL}\"]\n"
    )
}
