//! The settings file, `<home>/.runvil/gateway-v2/settings.toml` in the MVP
//! (PLAN.md, the owner's decision 1), with the key names of the spec's
//! configuration file (SPEC section 2).
//!
//! On first run the file is written with a fresh random key (S-2.15: kept in
//! plain text until stage 2 adds encrypted keys), the listen address
//! `127.0.0.1:0` and the profile `default` (C-12.1), which loads the MVP's
//! model [`FIRST_RUN_MODEL`] at a [`FIRST_RUN_CONTEXT`]-token context
//! (PLAN.md, first-run settings). An existing file is never overwritten.
//! The MVP reads only `[server] bind` and `api_key`, `[local]
//! llama_server_path` (S-13.1), `[hf] base_url` and `token` (S-2.25), each
//! `[[local_model]]`'s `name`, `source`, `context` and `thinking` (S-6.21),
//! `[timeouts] load_stall_seconds` and `load_max_seconds` (S-1.11) and
//! `keepalive_seconds` (S-8.1), and the
//! `models` of the `[[profile]]` named `default`.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use rand::TryRng as _;
use serde::Deserialize;

/// The listen address when the file names none (S-2.21).
pub(crate) const DEFAULT_BIND: &str = "127.0.0.1:0";

/// The one profile the MVP serves, always (PLAN.md, the conductor's
/// sprint-1 choice: no saved selection until stage 2, C-12.2).
pub(crate) const PROFILE: &str = "default";

/// The model the first-run profile loads, named by its source (PLAN.md,
/// the owner's decision 2).
pub(crate) const FIRST_RUN_MODEL: &str = "Qwen/Qwen3-4B-GGUF:Q4_K_M";

/// The first-run model's context, in tokens (PLAN.md, first-run settings).
pub(crate) const FIRST_RUN_CONTEXT: u32 = 16_384;

/// `[timeouts] load_stall_seconds` when left out (S-2.22).
pub(crate) const DEFAULT_LOAD_STALL_SECONDS: u64 = 600;

/// `[timeouts] load_max_seconds` when left out (S-2.22).
pub(crate) const DEFAULT_LOAD_MAX_SECONDS: u64 = 3600;

/// `[timeouts] keepalive_seconds` when left out (S-2.22).
pub(crate) const DEFAULT_KEEPALIVE_SECONDS: u64 = 5;

/// The values `[[local_model]] thinking` may take (S-6.21).
pub(crate) const THINKING_VALUES: [&str; 3] = ["never", "always", "switchable"];

/// Hugging Face's address when `[hf] base_url` is left out (S-2.25).
pub(crate) const DEFAULT_HF_BASE_URL: &str = "https://huggingface.co";

/// One `[[local_model]]` entry, as far as the MVP reads it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct LocalModel {
    /// Its name (S-9.8).
    pub(crate) name: String,
    /// Where its file comes from: `org/repo:QUANT` for a Hugging Face model
    /// (S-18.2).
    pub(crate) source: String,
    /// Its context, in tokens; `None` when left out.
    #[serde(default)]
    pub(crate) context: Option<u32>,
    /// `thinking`: `never`, `always` or `switchable` (S-6.21); `None` when
    /// left out. Checked by [`parse`].
    #[serde(default)]
    pub(crate) thinking: Option<String>,
}

/// The Gateway's bearer key (C-10.1). Never shown by `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ApiKey(String);

impl ApiKey {
    /// The key's text.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// A key with this text, for unit tests.
    #[cfg(test)]
    pub(crate) fn for_tests(key: &str) -> Self {
        Self(key.to_owned())
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(<redacted>)")
    }
}

/// The settings the MVP uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Settings {
    /// `[server] bind`: where to listen.
    pub(crate) bind: SocketAddr,
    /// `[server] api_key`: the bearer key.
    pub(crate) api_key: ApiKey,
    /// `[local] llama_server_path`: the model server program to use
    /// (S-13.1); `None` when left out or empty.
    pub(crate) llama_server_path: Option<PathBuf>,
    /// `[hf] base_url` without a trailing `/` (S-2.25).
    pub(crate) hf_base_url: String,
    /// `[hf] token`, when written and not blank (S-2.25). Never logged.
    pub(crate) hf_token: Option<String>,
    /// The `[[local_model]]` entries, in the file's order.
    pub(crate) local_models: Vec<LocalModel>,
    /// The `models` of the profile [`PROFILE`], in order (S-1.2); empty
    /// when the file has no such profile.
    pub(crate) profile_models: Vec<String>,
    /// `[timeouts] load_stall_seconds` (S-1.11, S-2.22).
    pub(crate) load_stall_seconds: u64,
    /// `[timeouts] load_max_seconds` (S-1.11, S-2.22).
    pub(crate) load_max_seconds: u64,
    /// `[timeouts] keepalive_seconds` (S-8.1, S-2.22).
    pub(crate) keepalive_seconds: u64,
}

/// Why the settings could not be had.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SettingsError {
    /// The settings folder could not be made.
    #[error("cannot make the settings folder {}", path.display())]
    Folder {
        /// The folder.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The file could not be read.
    #[error("cannot read config file {}", path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The first-run file could not be written.
    #[error("cannot write the first-run config file {}", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// No random key could be made.
    #[error("cannot make a random key: {0}")]
    Random(String),
    /// The file is not TOML of the right shape.
    #[error("in config file {}: {message}", path.display())]
    Parse {
        /// The file.
        path: PathBuf,
        /// What the TOML reader said.
        message: String,
    },
    /// The file breaks the checks (S-2.4's message form).
    #[error("in config file {}: {} problem(s): {}", path.display(), problems.len(), problems.join("; "))]
    Invalid {
        /// The file.
        path: PathBuf,
        /// Every problem found.
        problems: Vec<String>,
    },
}

/// The settings file as written.
#[derive(Debug, Default, Deserialize)]
struct Document {
    #[serde(default)]
    server: Server,
    #[serde(default)]
    local: Local,
    #[serde(default)]
    hf: Hf,
    #[serde(default)]
    timeouts: Timeouts,
    #[serde(default)]
    local_model: Vec<LocalModel>,
    #[serde(default)]
    profile: Vec<Profile>,
}

/// `[hf]` as written.
#[derive(Debug, Default, Deserialize)]
struct Hf {
    base_url: Option<String>,
    token: Option<String>,
}

/// `[timeouts]` as written: the load limits and the keep-alive interval
/// (S-2.22).
#[derive(Debug, Default, Deserialize)]
#[expect(
    clippy::struct_field_names,
    reason = "the fields are the settings file's key names (S-2.22)"
)]
struct Timeouts {
    load_stall_seconds: Option<i64>,
    load_max_seconds: Option<i64>,
    keepalive_seconds: Option<i64>,
}

impl Timeouts {
    /// `load_stall_seconds`, `load_max_seconds` and `keepalive_seconds`,
    /// each defaulted and checked (S-2.22).
    fn checked(&self, problems: &mut Vec<String>) -> (u64, u64, u64) {
        let mut get = |key, value, default| at_least_one(key, value, default, problems);
        let stall = get(
            "load_stall_seconds",
            self.load_stall_seconds,
            DEFAULT_LOAD_STALL_SECONDS,
        );
        let max = get(
            "load_max_seconds",
            self.load_max_seconds,
            DEFAULT_LOAD_MAX_SECONDS,
        );
        let keepalive = get(
            "keepalive_seconds",
            self.keepalive_seconds,
            DEFAULT_KEEPALIVE_SECONDS,
        );
        (stall, max, keepalive)
    }
}

/// One `[[profile]]` as written.
#[derive(Debug, Deserialize)]
struct Profile {
    name: String,
    #[serde(default)]
    models: Vec<String>,
}

/// `[local]` as written: only what the MVP reads.
#[derive(Debug, Default, Deserialize)]
struct Local {
    llama_server_path: Option<String>,
}

/// `[server]` as written.
#[derive(Debug, Default, Deserialize)]
struct Server {
    bind: Option<String>,
    api_key: Option<String>,
}

/// Reads the settings file at `path`, writing the first-run file there
/// first when there is none (making its folder), by way of the new file
/// `temp` in the same folder. Also says whether it was written now.
pub(crate) fn load_or_create(path: &Path, temp: &Path) -> Result<(Settings, bool), SettingsError> {
    let created = if path.exists() {
        false
    } else {
        create_first_run(path, temp)?
    };
    let text = fs::read_to_string(path).map_err(|source| SettingsError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    Ok((parse(path, &text)?, created))
}

/// Writes the first-run file at `path` so it is never seen half written
/// and never replaces one that exists: the text goes to `temp` (any
/// leftover there is replaced), is synced, then is linked in as `path`,
/// which fails if `path` exists. `temp` is removed either way. Says whether
/// it was written (`false`: another file appeared first).
fn create_first_run(path: &Path, temp: &Path) -> Result<bool, SettingsError> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|source| SettingsError::Folder {
            path: folder.to_path_buf(),
            source,
        })?;
    }
    let text = first_run_text(&new_key()?);
    let written = write_synced(temp, text.as_bytes()).and_then(|()| fs::hard_link(temp, path));
    let _ = fs::remove_file(temp);
    match written {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(source) => Err(SettingsError::Write {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Writes `bytes` to `path`, replacing any file there, and syncs.
fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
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
         \n\
         [[local_model]]\n\
         name = \"{FIRST_RUN_MODEL}\"\n\
         source = \"{FIRST_RUN_MODEL}\"\n\
         context = {FIRST_RUN_CONTEXT}\n\
         \n\
         [[profile]]\n\
         name = \"{PROFILE}\"\n\
         models = [\"{FIRST_RUN_MODEL}\"]\n"
    )
}

/// `message` with every value written for an `api_key` or a `token` (the
/// Hugging Face token) in `text` replaced by `<redacted>`, so a TOML error
/// that quotes a wrongly written secret never shows it (S-3.15). Each piece
/// of such a value (between quotes, brackets, commas and spaces) is hidden,
/// longest first.
fn hide_written_keys(message: &str, text: &str) -> String {
    let mut pieces: Vec<&str> = Vec::new();
    for line in text.lines() {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let last = name.rsplit('.').next().unwrap_or(name);
        if !matches!(last.trim().trim_matches(['"', '\'']), "api_key" | "token") {
            continue;
        }
        pieces.push(value.trim());
        pieces.extend(
            value
                .split(|c: char| c.is_whitespace() || "\"'[],{}".contains(c))
                .filter(|piece| !piece.is_empty()),
        );
    }
    pieces.sort_by_key(|piece| std::cmp::Reverse(piece.len()));
    let mut message = message.to_owned();
    for piece in pieces.into_iter().filter(|piece| !piece.is_empty()) {
        message = message.replace(piece, crate::log::mask::REDACTED);
    }
    message
}

/// Reads and checks the settings in `text`, read from `path`.
pub(crate) fn parse(path: &Path, text: &str) -> Result<Settings, SettingsError> {
    let document: Document = toml::from_str(text).map_err(|error| {
        let message = hide_written_keys(error.message().trim(), text);
        let message = match error.span() {
            Some(span) => {
                let line = text.get(..span.start).unwrap_or(text).matches('\n').count() + 1;
                format!("line {line}: {message}")
            }
            None => message,
        };
        SettingsError::Parse {
            path: path.to_path_buf(),
            message,
        }
    })?;
    let mut problems = Vec::new();
    let bind_text = document.server.bind.as_deref().unwrap_or(DEFAULT_BIND);
    let bind = bind_text.trim().parse::<SocketAddr>().ok();
    if bind.is_none() {
        problems.push(format!(
            "server.bind: expected an address and port such as {DEFAULT_BIND}, found {bind_text:?}"
        ));
    }
    let api_key = match document.server.api_key {
        None => {
            problems.push("server.api_key is missing".to_owned());
            None
        }
        Some(key) if key.is_empty() => {
            problems.push("server.api_key must not be empty".to_owned());
            None
        }
        Some(key) if key.contains(['\r', '\n']) => {
            problems.push("server.api_key must not hold a line break".to_owned());
            None
        }
        Some(key) => Some(ApiKey(key)),
    };
    let llama_server_path = document
        .local
        .llama_server_path
        .filter(|path| !path.trim().is_empty());
    if let Some(path) = &llama_server_path
        && is_network_path(path)
    {
        problems.push(network_path_problem(
            "local.llama_server_path",
            Path::new(path),
        ));
    }
    let hf_base_url = document
        .hf
        .base_url
        .map(|url| url.trim().trim_end_matches('/').to_owned())
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| DEFAULT_HF_BASE_URL.to_owned());
    let hf_token = document.hf.token.filter(|token| !token.trim().is_empty());
    let (load_stall_seconds, load_max_seconds, keepalive_seconds) =
        document.timeouts.checked(&mut problems);
    for model in &document.local_model {
        if let Some(thinking) = &model.thinking
            && !THINKING_VALUES.contains(&thinking.as_str())
        {
            problems.push(format!(
                "local_model \"{}\".thinking: one of never, always, switchable",
                model.name
            ));
        }
    }
    let profile_models = document
        .profile
        .into_iter()
        .find(|profile| profile.name == PROFILE)
        .map_or_else(Vec::new, |profile| profile.models);
    match (bind, api_key) {
        (Some(bind), Some(api_key)) if problems.is_empty() => Ok(Settings {
            bind,
            api_key,
            llama_server_path: llama_server_path.map(PathBuf::from),
            hf_base_url,
            hf_token,
            local_models: document.local_model,
            profile_models,
            load_stall_seconds,
            load_max_seconds,
            keepalive_seconds,
        }),
        _ => Err(SettingsError::Invalid {
            path: path.to_path_buf(),
            problems,
        }),
    }
}

/// Whether the path written `text` names another computer or a device
/// (S-2.18): on Windows, after surrounding spaces, two `\` or `/` in any
/// mix, or `\??\`. Judged from the text alone, so nothing is contacted.
pub(crate) fn is_network_path(text: &str) -> bool {
    let text = text.trim();
    cfg!(windows)
        && (text.starts_with(r"\??\")
            || text
                .get(..2)
                .is_some_and(|start| start.chars().all(|c| c == '\\' || c == '/')))
}

/// S-2.18's refusal of the network or device path `path` named by `setting`.
pub(crate) fn network_path_problem(setting: &str, path: &Path) -> String {
    format!(
        "{setting} ({}) is a network or device path; only files and folders on this computer's drives may be named (Windows would contact the computer it names)",
        path.display()
    )
}

/// `[timeouts] <key>`: `value`, or `default` when left out; a value below 1
/// is a problem (S-2.4) and gives `default`.
fn at_least_one(key: &str, value: Option<i64>, default: u64, problems: &mut Vec<String>) -> u64 {
    match value.map(u64::try_from) {
        None => default,
        Some(Ok(value)) if value >= 1 => value,
        Some(_) => {
            problems.push(format!("timeouts.{key} must be at least 1"));
            default
        }
    }
}

#[cfg(test)]
#[path = "settings-tests.rs"]
mod tests;
