//! The first-run files (C-12.1): `gateway.toml` with a fresh key, and the
//! profile selection beside it, each written so it is never seen half
//! written and never replaces a file that is there.

use std::fmt::Write as _;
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
pub(super) fn create_first_run(
    path: &Path,
    temp: &Path,
    speech: &dyn Fn() -> Speech,
) -> Result<bool, SettingsError> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|source| SettingsError::Folder {
            path: folder.to_path_buf(),
            source,
        })?;
    }
    let text = first_run_text(&new_key()?, speech());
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

/// Whether the first-run file holds the recommended speech models (C-3.11):
/// the installer's "Speech to Text" choice, read only when the file is
/// written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Speech {
    /// Include them: the installer's value is absent (or any value but
    /// DWORD 0), or there was no installer.
    Included,
    /// Leave them out: the installer's value is DWORD 0.
    Declined,
}

/// When the installer declined speech, whether profile `default` still
/// names the first-run local model ([`FIRST_RUN_MODEL`]): yes, only the
/// speech models are dropped (the owner's answer, 2026-11-21: A;
/// OVERNIGHT-DECISIONS.md 120). `false` would be the spec's literal reading
/// (S-23.3: "profile `default` names nothing"). The local model's entry is
/// written either way.
pub(crate) const DECLINED_SPEECH_KEEPS_LOCAL_MODEL: bool = true;

/// One recommended speech model (S-23.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SpeechModel {
    /// Its name.
    pub(crate) name: &'static str,
    /// `interim` or `final`.
    pub(crate) role: &'static str,
    /// Where its file comes from.
    pub(crate) source: &'static str,
    /// The file's SHA-256 pin.
    pub(crate) sha256: &'static str,
    /// The existing format's memory estimate, as written (no effect).
    pub(crate) vram_gb: &'static str,
}

/// The recommended speech models, S-23.3's exact entries and pins.
pub(crate) const RECOMMENDED_SPEECH_MODELS: [SpeechModel; 2] = [
    SpeechModel {
        name: "whisper-base-en",
        role: "interim",
        source: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin",
        sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
        vram_gb: "1.0",
    },
    SpeechModel {
        name: "whisper-small-en",
        role: "final",
        source: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en.bin",
        sha256: "c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d",
        vram_gb: "2.0",
    },
];

/// The models profile `default` names in the first-run file: the local
/// model and the speech models; with speech declined, none, or only the
/// local model when `keep_local_when_declined` (the owner's answer,
/// [`DECLINED_SPEECH_KEEPS_LOCAL_MODEL`]).
pub(crate) fn default_profile_models(
    speech: Speech,
    keep_local_when_declined: bool,
) -> Vec<&'static str> {
    match speech {
        Speech::Included => std::iter::once(FIRST_RUN_MODEL)
            .chain(RECOMMENDED_SPEECH_MODELS.iter().map(|model| model.name))
            .collect(),
        Speech::Declined if keep_local_when_declined => vec![FIRST_RUN_MODEL],
        Speech::Declined => Vec::new(),
    }
}

/// The first-run file's text for `key` and the installer's `speech`
/// choice: only the contract's settings, in the spec's section order
/// (S-2.1: `[[local_model]]`, `[[stt_model]]`, `[[profile]]`).
pub(crate) fn first_run_text(key: &str, speech: Speech) -> String {
    let mut text = format!(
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
         \n"
    );
    if speech == Speech::Included {
        for model in &RECOMMENDED_SPEECH_MODELS {
            let _ = write!(
                text,
                "[[stt_model]]\n\
                 name = \"{}\"\n\
                 role = \"{}\"\n\
                 source = \"{}\"\n\
                 sha256 = \"{}\"\n\
                 vram_gb = {}\n\
                 \n",
                model.name, model.role, model.source, model.sha256, model.vram_gb
            );
        }
    }
    let models = default_profile_models(speech, DECLINED_SPEECH_KEEPS_LOCAL_MODEL)
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = write!(
        text,
        "[[profile]]\n\
         name = \"{PROFILE}\"\n\
         models = [{models}]\n"
    );
    text
}

#[cfg(test)]
#[path = "first_run-tests.rs"]
mod tests;
