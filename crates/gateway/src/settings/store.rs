//! The saved keys (S-2.13, S-2.14): `gateway.secrets.toml` beside the
//! settings file, one entry per saved key, each encrypted under the key in
//! `<home>/.runvil/secret.key` ([`key_file`], [`cipher`]).
//!
//! An entry holds the setting it belongs to (`setting`), the format version
//! (`version`, [`FORMAT_VERSION`]), the nonce and the encrypted value with
//! its tag, each as lower-case hexadecimal (`nonce`, `sealed`), and when it
//! was saved (`saved`). Every save uses a fresh random nonce and writes the
//! whole file safely ([`super::safe_write`], S-2.33); entries for other
//! settings are kept as they are, readable or not.
//!
//! A saved key that cannot be read (the key file missing or damaged, an
//! unknown version, a nonce that is not 12 bytes, a value that does not
//! decrypt or is not UTF-8) reads as "must be entered again" with the
//! reason, and a warning names it (S-2.14; the owner's answer,
//! OVERNIGHT-DECISIONS.md 358). Saved keys join the log's hidden values as
//! soon as they are read ([`Saved::hide`], S-3.15). A saved key never
//! appears in plain text in a file the Gateway writes.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rand::TryRng as _;

use self::cipher::NONCE_LEN;
use self::entries::Entry;
use self::key_file::{Key, KeyFile};
use super::safe_write;
use crate::log::Secrets;

pub(crate) mod cipher;
mod entries;
pub(crate) mod key_file;
mod next;
pub(crate) mod owner_only;

pub(crate) use next::Raw;

/// The format version of the entries this Gateway writes and reads.
pub(crate) const FORMAT_VERSION: i64 = 1;

/// The setting under which the Gateway's own generated key is saved
/// (S-2.15).
pub(crate) const OWN_KEY: &str = "server.api_key";

/// A saved key's text. Never shown by `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Secret(String);

impl Secret {
    /// The key's text.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

/// One saved key as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Status {
    /// It was read.
    Set(Secret),
    /// It cannot be read and must be entered again (S-2.14); why.
    Reenter(String),
}

/// The saved keys as read at start-up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Saved {
    /// Each setting with a saved key, in the file's order.
    keys: Vec<(String, Status)>,
    /// Why the store itself could not be read, with its path.
    problem: Option<String>,
}

impl Saved {
    /// Saved keys that were all read, for unit tests.
    #[cfg(test)]
    pub(crate) fn for_tests(keys: &[(&str, &str)]) -> Self {
        Self {
            keys: keys
                .iter()
                .map(|(name, value)| ((*name).to_owned(), Status::Set(Secret((*value).to_owned()))))
                .collect(),
            problem: None,
        }
    }

    /// The saved key of `setting`, as read; `None` when there is none.
    pub(crate) fn status(&self, setting: &str) -> Option<&Status> {
        self.keys
            .iter()
            .find(|(name, _)| name == setting)
            .map(|(_, status)| status)
    }

    /// Every setting with a saved key, readable or not, in the file's
    /// order.
    pub(crate) fn settings(&self) -> Vec<String> {
        self.keys.iter().map(|(name, _)| name.clone()).collect()
    }

    /// The saved key of `setting` when it could be read.
    pub(crate) fn value(&self, setting: &str) -> Option<&str> {
        match self.status(setting) {
            Some(Status::Set(secret)) => Some(secret.as_str()),
            _ => None,
        }
    }

    /// The settings whose saved keys must be entered again on the Settings
    /// page, in the file's order (the Gateway's own key is made anew
    /// instead, S-2.15).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "kept for the Settings page, which shows these keys later (OVERNIGHT-DECISIONS.md 358)"
        )
    )]
    pub(crate) fn reenter(&self) -> Vec<&str> {
        self.keys
            .iter()
            .filter(|(name, status)| name != OWN_KEY && matches!(status, Status::Reenter(_)))
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// The warnings for the log: one for each saved key that must be
    /// entered again, naming it and why, and one when the store itself
    /// cannot be read.
    pub(crate) fn warnings(&self) -> Vec<String> {
        let store = self.problem.iter().map(|problem| {
            format!(
                "{problem}; keys saved from the Settings page cannot be used until they are entered again there"
            )
        });
        let keys = self.keys.iter().filter_map(|(name, status)| match status {
            Status::Reenter(why) if name != OWN_KEY => Some(format!(
                "{} ({name}) saved from the Settings page cannot be read ({why}); it must be entered again on the Settings page",
                label(name)
            )),
            _ => None,
        });
        store.chain(keys).collect()
    }

    /// Hides every saved key that was read from every log line from now on
    /// (S-3.15).
    pub(crate) fn hide(&self, secrets: &Secrets) {
        for (_, status) in &self.keys {
            if let Status::Set(secret) = status {
                secrets.hide(secret.as_str());
            }
        }
    }
}

/// The saved key of `setting` in plain words, for the log.
fn label(setting: &str) -> String {
    match setting {
        HF_TOKEN => "the Hugging Face token".to_owned(),
        "tools.web_search.api_key" => "the web search key".to_owned(),
        OWN_KEY => "the Gateway's own key".to_owned(),
        _ => match setting
            .strip_prefix("endpoint.")
            .and_then(|rest| rest.strip_suffix(".api_key"))
        {
            Some(id) => format!("the key of endpoint {id}"),
            None => format!("the key of {setting}"),
        },
    }
}

/// Where the saved keys are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Store {
    /// `gateway.secrets.toml` beside the settings file.
    file: PathBuf,
    /// `<home>/.runvil/secret.key`.
    key_file: PathBuf,
}

impl Store {
    /// The store `file` with its key in `key_file`.
    pub(crate) fn new(file: PathBuf, key_file: PathBuf) -> Self {
        Self { file, key_file }
    }

    /// The store's file.
    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    /// Reads every saved key. With no store there is none; a store that
    /// cannot be read is named in [`Saved::warnings`]. When a setting has
    /// several entries, the last counts.
    pub(crate) fn read(&self) -> Saved {
        let entries = match self.entries() {
            Ok(entries) => entries,
            Err(problem) => {
                return Saved {
                    keys: Vec::new(),
                    problem: Some(problem),
                };
            }
        };
        let key = key_file::read(&self.key_file);
        let mut keys: Vec<(String, Status)> = Vec::new();
        for entry in entries {
            let status = self.open(&entry, &key);
            keys.retain(|(name, _)| *name != entry.setting);
            keys.push((entry.setting, status));
        }
        Saved {
            keys,
            problem: None,
        }
    }

    /// The entries in the store; none when there is no store. Why, with the
    /// store's path, when it cannot be read.
    fn entries(&self) -> Result<Vec<Entry>, String> {
        match fs::read_to_string(&self.file) {
            Ok(text) => entries::parse(&text)
                .map_err(|why| format!("{} cannot be read ({why})", self.file.display())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(format!("{} cannot be read: {error}", self.file.display())),
        }
    }

    /// The saved key in `entry`, read with the key file `key` (S-2.14).
    fn open(&self, entry: &Entry, key: &KeyFile) -> Status {
        let reenter = |why: &str| Status::Reenter(why.to_owned());
        if entry.version != Some(FORMAT_VERSION) {
            return reenter("its format version is unknown");
        }
        let nonce = entry
            .nonce
            .as_deref()
            .and_then(hex_decode)
            .and_then(|bytes| <[u8; NONCE_LEN]>::try_from(bytes).ok());
        let Some(nonce) = nonce else {
            return reenter("its nonce is not 12 bytes");
        };
        let key = match self.usable(key.clone()) {
            Ok(key) => key,
            Err(why) => return Status::Reenter(why),
        };
        let plain = entry
            .sealed
            .as_deref()
            .and_then(hex_decode)
            .and_then(|sealed| cipher::open(&key.0, nonce, &entry.setting, &sealed));
        let Some(plain) = plain else {
            return Status::Reenter(format!(
                "it does not decrypt with the key in {}",
                self.key_file.display()
            ));
        };
        String::from_utf8(plain).map_or_else(
            |_| reenter("it is not UTF-8 text"),
            |text| Status::Set(Secret(text)),
        )
    }

    /// The key in `key`, or why it cannot be used, with the key file's path.
    fn usable(&self, key: KeyFile) -> Result<Key, String> {
        match key {
            KeyFile::Key(key) => Ok(key),
            KeyFile::Missing => Err(format!(
                "the key file {} is missing",
                self.key_file.display()
            )),
            KeyFile::Damaged => Err(key_file::damaged(&self.key_file)),
            KeyFile::Unreadable(why) => Err(format!(
                "the key file {} cannot be read: {why}",
                self.key_file.display()
            )),
        }
    }

    /// The key to save with: the key file's, or a new one in a new key file
    /// when there is none (S-2.13, S-2.14).
    fn key_for_saving(&self) -> Result<Key, String> {
        let read = key_file::read(&self.key_file);
        if read != KeyFile::Missing {
            return self.usable(read);
        }
        let cannot = |error: io::Error| {
            format!(
                "cannot make the key file {}: {error}",
                self.key_file.display()
            )
        };
        if let Some(folder) = self.key_file.parent() {
            fs::create_dir_all(folder).map_err(cannot)?;
        }
        let key = Key(random()?);
        let temp = safe_write::temp_beside(&self.key_file).map_err(cannot)?;
        let made = key_file::create(&self.key_file, &temp, &key).map_err(cannot)?;
        self.usable(made)
    }

    /// Saves `value` as the key of `setting`, replacing any saved before;
    /// the other entries are kept as they are. The key file is made when
    /// there is none. The reason, with the file's path, when it cannot be
    /// saved: the key file is damaged or unreadable, the store cannot be
    /// read (it is then kept as it is), or a file cannot be written.
    pub(crate) fn save(&self, setting: &str, value: &str) -> Result<(), String> {
        let mut entries = self
            .entries()
            .map_err(|problem| format!("{problem}; it is kept as it is"))?;
        let entry = self.sealed(setting, value)?;
        entries.retain(|entry| entry.setting != setting);
        entries.push(entry);
        safe_write::replace_private(&self.file, entries::render(&entries).as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", self.file.display()))
    }

    /// The entry of `value` as the key of `setting`, encrypted under a
    /// fresh nonce with the key file's key (made when there is none).
    fn sealed(&self, setting: &str, value: &str) -> Result<Entry, String> {
        let key = self.key_for_saving()?;
        let nonce = random::<NONCE_LEN>()?;
        let sealed = cipher::seal(&key.0, nonce, setting, value.as_bytes())
            .ok_or_else(|| format!("cannot encrypt the key of {setting}"))?;
        let saved = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .ok();
        Ok(Entry {
            setting: setting.to_owned(),
            version: Some(FORMAT_VERSION),
            nonce: Some(hex_encode(&nonce)),
            sealed: Some(hex_encode(&sealed)),
            saved,
        })
    }
}

/// `N` bytes from the operating system's random source.
fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0u8; N];
    rand::rngs::SysRng
        .try_fill_bytes(&mut bytes)
        .map_err(|error| format!("cannot make random bytes: {error}"))?;
    Ok(bytes)
}

/// The setting under which a Hugging Face token saved from the Settings
/// page is kept.
pub(crate) const HF_TOKEN: &str = "hf.token";

/// The Hugging Face token in effect (S-2.2, S-18.13): `[hf] token` from the
/// settings file (`file`), else the `HF_TOKEN` variable (`variable`), else
/// the token saved from the Settings page; each only when not blank, and
/// without surrounding spaces.
pub(crate) fn hf_token(
    file: Option<&str>,
    variable: Option<&str>,
    saved: &Saved,
) -> Option<String> {
    [file, variable, saved.value(HF_TOKEN)]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|token| !token.is_empty())
        .map(str::to_owned)
}

/// `bytes` as lower-case hexadecimal.
pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|byte| [HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 0x0f)]])
        .map(char::from)
        .collect()
}

/// The bytes the hexadecimal `text` (either letter case) stands for;
/// `None` when it is not an even number of hexadecimal digits.
pub(crate) fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let digit = |byte: u8| {
        char::from(byte)
            .to_digit(16)
            .and_then(|d| u8::try_from(d).ok())
    };
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    bytes
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

#[cfg(test)]
#[path = "store-tests.rs"]
mod tests;
