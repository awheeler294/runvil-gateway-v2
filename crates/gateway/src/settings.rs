//! The settings file, `gateway.toml`, found as C-12.1 says
//! ([`crate::startup::config_file`]), in the format of SPEC section 2.
//!
//! On first run `<home>/.runvil/gateway.toml` is written with a fresh random
//! key (C-12.1), the
//! listen address `127.0.0.1:0`, `trust_loopback = true` and the profile
//! `default` (C-12.1), selected in `gateway.state.toml` beside it, which loads the MVP's
//! model [`FIRST_RUN_MODEL`] at a [`FIRST_RUN_CONTEXT`]-token context with its
//! conversation memory at 8 bits ([`FIRST_RUN_MEMORY_FORMAT`]; PLAN.md,
//! first-run settings), and the recommended speech models unless the
//! installer declined them (C-3.11, S-23.3; [`first_run`]). An existing
//! file is never overwritten. A file with no `[server] api_key` at all gets
//! the Gateway's own key, saved encrypted ([`own_key()`], S-2.15; the saved
//! keys: [`store`], S-2.13). Settings files are written safely
//! ([`safe_write`], S-2.33).
//!
//! Reading a file: its `${NAME}` references are resolved ([`expand`],
//! S-2.3, with the `.env` beside it loaded first, [`dot_env`]); every
//! section and key is checked against the spec's list ([`schema`],
//! [`keys`], [`values`]: unknown ones, wrong kinds and ranges, S-2.4,
//! S-2.5, S-2.32) and against the rules across entries ([`rules`]: names
//! used twice, profiles, aliases, connections). Every problem is reported
//! at once. Keys the spec accepts with no effect give a log line each.
//!
//! Of what is checked, the Gateway uses `[server] bind`, `api_key`,
//! `trust_loopback` (S-3.2), `lan_access` and `lan_port` (S-2.28) and
//! `max_request_mb` (S-2.29) ([`server`]), `[local] cache_dir`, `model_storage_dir` and
//! `[hf] cache_dir` ([`folders`], S-2.16), `[local] llama_server_path`
//! (S-13.1), `[hf] base_url` and `token` (S-2.25), each
//! `[[local_model]]`'s `name`, `source` and its `sha256` pin (S-18.37,
//! [`pins`]), `context`, `thinking` (S-6.21),
//! `cache_type_k` and `cache_type_v` (S-11.8), `parallel`, `gpu_layers`,
//! `flash_attention` and `n_predict` (S-11.5, S-11.6, S-10.29, S-11.25),
//! `chat_template_file` (S-11.19, [`model_paths`]); `extra_args` and
//! `chat_template` as far as [`model_edits`] checks them; and `kind`, `description`, `parallel_tool_calls`, `max_output` and
//! `default_temperature` for the model list (S-9.2) ([`model`]),
//! `[timeouts] load_stall_seconds` and `load_max_seconds` (S-1.11),
//! `keepalive_seconds` (S-8.1), `first_token_seconds` (S-8.5) and
//! `stream_stall_seconds` (S-8.6), and every `[[profile]]`, of which the
//! one chosen at start loads its models ([`profiles`]). The other keys are read
//! and checked, and used as their features are built.

use std::fmt;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use problem::{Place, Problems};

pub(crate) mod apply;
pub(crate) mod dot_env;
mod expand;
mod first_run;
mod folders;
mod hide;
mod keys;
pub(crate) mod live;
mod lock;
mod model;
mod model_edits;
mod model_paths;
mod network;
mod own_key;
mod pins;
pub(crate) mod problem;
pub(crate) mod profiles;
pub(crate) mod protected;
pub(crate) mod revision;
mod routes;
mod rules;
pub(crate) mod safe_write;
pub(crate) mod scan_dirs;
mod schema;
mod server;
pub(crate) mod stage;
pub(crate) mod store;
mod timeouts;
mod values;
pub(crate) mod view;

pub(crate) use first_run::Speech;
#[cfg(test)]
pub(crate) use first_run::first_run_text;
pub(crate) use first_run::{first_run_state_text, new_key};
pub(crate) use folders::Folders;
pub(crate) use model::{GpuLayers, LocalModel, Written};
pub(crate) use model_paths::{TemplateFile, refused_now as template_refused_now};
pub(crate) use network::{is_network_path, network_path_problem, settings_file_place, untouchable};
pub(crate) use own_key::{own_key, unsaved_key};
pub(crate) use safe_write::create_new;
pub(crate) use values::budget_problem;

/// `[server] max_request_mb` when left out (S-2.29).
pub(crate) const DEFAULT_MAX_REQUEST_MB: u64 = 64;

/// The listen address when the file names none (S-2.21).
pub(crate) const DEFAULT_BIND: &str = "127.0.0.1:0";

/// The profile the first-run file defines and selects (C-12.1).
pub(crate) const PROFILE: &str = "default";

/// The model the first-run profile loads, named by its source (PLAN.md,
/// the owner's decision 2).
pub(crate) const FIRST_RUN_MODEL: &str = "Qwen/Qwen3-4B-GGUF:Q4_K_M";

/// The first-run model's context, in tokens (PLAN.md, first-run settings:
/// the owner's decision of 2026-11-19, the least Workshop's chat agent
/// accepts).
pub(crate) const FIRST_RUN_CONTEXT: u32 = 32_768;

/// The first-run model's `cache_type_k` and `cache_type_v` (S-11.8): its
/// conversation memory at 8 bits (PLAN.md, the owner's decision of
/// 2026-11-19).
pub(crate) const FIRST_RUN_MEMORY_FORMAT: &str = "q8_0";

/// Hugging Face's address when `[hf] base_url` is left out (S-2.25).
pub(crate) const DEFAULT_HF_BASE_URL: &str = "https://huggingface.co";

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
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settings {
    /// `[server] bind`: where to listen.
    pub(crate) bind: SocketAddr,
    /// `[server] api_key`: the bearer key.
    pub(crate) api_key: ApiKey,
    /// `[server] trust_loopback`: whether programs on this computer may
    /// use the routes S-3.2 lists without a key (C-10.2).
    pub(crate) trust_loopback: bool,
    /// `[server] lan_port` while `[server] lan_access` is on: the port the
    /// home-network listener takes (S-2.28); `None` while it is off.
    pub(crate) home_network: Option<u16>,
    /// `[local] llama_server_path`: the model server program to use
    /// (S-13.1); `None` when left out or empty.
    pub(crate) llama_server_path: Option<PathBuf>,
    /// `[hf] base_url` without a trailing `/` (S-2.25).
    pub(crate) hf_base_url: String,
    /// `[hf] token`, when written and not blank (S-2.25). Never logged.
    pub(crate) hf_token: Option<String>,
    /// The `[[local_model]]` entries, in the file's order.
    pub(crate) local_models: Vec<LocalModel>,
    /// The `[[profile]]` entries, in the file's order (C-7.1).
    pub(crate) profiles: Vec<profiles::Profile>,
    /// `[timeouts] load_stall_seconds` (S-1.11, S-2.22).
    pub(crate) load_stall_seconds: u64,
    /// `[timeouts] load_max_seconds` (S-1.11, S-2.22).
    pub(crate) load_max_seconds: u64,
    /// `[timeouts] keepalive_seconds` (S-8.1, S-2.22).
    pub(crate) keepalive_seconds: u64,
    /// `[timeouts] first_token_seconds` (S-8.5, S-2.22); 0 = no limit.
    pub(crate) first_token_seconds: u64,
    /// `[timeouts] stream_stall_seconds` (S-8.6, S-2.22).
    pub(crate) stream_stall_seconds: u64,
    /// `[local] cache_dir`, `model_storage_dir` and `[hf] cache_dir`
    /// (S-2.16, S-2.17).
    pub(crate) folders: Folders,
    /// `[local] embedding_model` as written, for the hidden models (S-19.5).
    pub(crate) embedding_model: Option<String>,
    /// `[server] max_request_mb` in bytes: the largest request body
    /// (S-2.29).
    pub(crate) request_limit: usize,
    /// One line for each key set that is accepted with no effect (S-2.5),
    /// for the log at start-up.
    pub(crate) notes: Vec<String>,
    /// The keys saved from the Settings page as read at start-up (S-2.13),
    /// with those that must be entered again (S-2.14), kept for the page.
    pub(crate) saved: store::Saved,
    /// The file as written at start-up, before its references were
    /// resolved, for `GET /admin/config` (S-2.6).
    pub(crate) written: view::Written,
}

/// Gives the Gateway's own key when the settings file has none (S-2.15);
/// asked only once the file passes every check.
pub(crate) type OwnKey<'a> = &'a mut dyn FnMut() -> Result<ApiKey, SettingsError>;

impl Settings {
    /// The `[[local_model]]` entries the profile `profile` names, in order
    /// (S-1.2); empty with no profile or no such profile. The speech models
    /// it names (S-23.3) are left out: loading them (S-23.5) is not built.
    pub(crate) fn start_up_models(&self, profile: Option<&str>) -> Vec<String> {
        self.profiles
            .iter()
            .find(|entry| Some(entry.name.as_str()) == profile)
            .map_or_else(Vec::new, |entry| entry.models.clone())
            .into_iter()
            .filter(|name| self.local_models.iter().any(|model| model.name == *name))
            .collect()
    }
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
    /// The file's own path names another computer or a device (S-2.18):
    /// S-2.18's message.
    #[error("{0}")]
    Refused(String),
    /// The file breaks the checks (S-2.4's message form).
    #[error("in config file {}: {} problem(s): {}", path.display(), problems.len(), problems.joined())]
    Invalid {
        /// The file.
        path: PathBuf,
        /// Every problem found, each where it is (E-1.5).
        problems: Problems,
    },
}

/// The settings file as written.
#[derive(Debug, Default, Deserialize)]
struct Document {
    #[serde(default)]
    server: server::Server,
    #[serde(default)]
    local: Local,
    #[serde(default)]
    hf: Hf,
    #[serde(default)]
    timeouts: timeouts::Timeouts,
    #[serde(default)]
    local_model: Vec<LocalModel>,
    #[serde(default)]
    profile: Vec<profiles::Profile>,
}

/// `[hf]` as written.
#[derive(Debug, Default, Deserialize)]
struct Hf {
    base_url: Option<String>,
    token: Option<String>,
    cache_dir: Option<String>,
}

/// `[local]` as written: only what the MVP reads.
#[derive(Debug, Default, Deserialize)]
struct Local {
    llama_server_path: Option<String>,
    cache_dir: Option<String>,
    model_storage_dir: Option<String>,
    scan_dirs: Option<toml::Value>,
    embedding_model: Option<String>,
}

/// Reads the settings file at `path`. When there is none and `may_create`
/// (the file is the default `<home>/.runvil/gateway.toml`, C-12.1), the
/// first-run file is written there first (making its folder), by way of the
/// new file `temp` in the same folder. Also says whether it was written now.
/// A file on another computer, a device or in another app's private folder
/// is refused, one on a drive letter
/// with no device now is not there ([`settings_file_place`], S-2.18), and
/// one over 1 MiB cannot be read.
/// `earlier` are problems found before the file was read (its `.env`
/// file's, S-2.3), reported with the file's own.
/// `speech` gives the installer's speech choice (C-3.11); it is asked only
/// when the first-run file is written. `own_key` gives the key when the
/// file has none (S-2.15).
pub(crate) fn load_or_create(
    path: &Path,
    temp: &Path,
    may_create: bool,
    earlier: &[String],
    speech: &dyn Fn() -> Speech,
    own_key: OwnKey<'_>,
) -> Result<(Settings, bool), SettingsError> {
    // Another computer, a device or a drive letter with no device now is
    // never touched (S-2.18); past 1 MiB the file is not read.
    settings_file_place(path)?;
    let created = if !may_create || path.exists() {
        false
    } else {
        first_run::create_first_run(path, temp, speech)?
    };
    let text = network::read_capped(path).map_err(|source| SettingsError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let var = |name: &str| std::env::var(name).ok();
    let settings = parse_with(path, &text, &var, earlier.to_vec(), own_key)?;
    Ok((settings, created))
}

/// Reads and checks the settings in `text`, read from `path`, with `${NAME}`
/// references resolved from the process's environment, and a new key that
/// is never saved when the file has none.
#[cfg(test)]
pub(crate) fn parse(path: &Path, text: &str) -> Result<Settings, SettingsError> {
    let var = |name: &str| std::env::var(name).ok();
    parse_with(path, text, &var, Vec::new(), &mut unsaved_key)
}

/// Reads and checks the settings in `text`, read from `path`, with
/// `${NAME}` references resolved through `var`; `problems` holds those
/// found before (S-2.3's `.env` lines), reported with the file's own.
/// With no `[server] api_key` at all, the key is `own_key`'s (S-2.15).
pub(crate) fn parse_with(
    path: &Path,
    text: &str,
    var: &dyn Fn(&str) -> Option<String>,
    problems: Vec<String>,
    own_key: OwnKey<'_>,
) -> Result<Settings, SettingsError> {
    parse_against(path, text, var, problems, own_key, None)
}

/// [`parse_with`] for a staged edit (S-2.7): each model's `extra_args` and
/// `chat_template` are compared with `on_disk`, the file on disk now with
/// its references resolved, as [`model_edits`] says.
pub(crate) fn parse_against(
    path: &Path,
    text: &str,
    var: &dyn Fn(&str) -> Option<String>,
    problems: Vec<String>,
    own_key: OwnKey<'_>,
    on_disk: Option<&toml::Table>,
) -> Result<Settings, SettingsError> {
    let (mut problems, mut notes) = (Problems::from(problems), Vec::new());
    let (document, key_written, written) =
        checked_document(path, text, var, (&mut problems, &mut notes), on_disk)?;
    let server = document.server.checked(&mut problems);
    let llama_server_path = document
        .local
        .llama_server_path
        .filter(|path| !path.trim().is_empty());
    if let Some(path) = &llama_server_path {
        let at = Place::key(&["local", "llama_server_path"]);
        if is_network_path(path) {
            problems.at(
                at,
                network_path_problem("local.llama_server_path", Path::new(path)),
            );
        } else if protected::is_private(Path::new(path.trim())) {
            problems.at(
                at,
                protected::private_problem("local.llama_server_path", path),
            );
        }
    }
    let hf_base_url = document
        .hf
        .base_url
        .map(|url| url.trim().trim_end_matches('/').to_owned())
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| DEFAULT_HF_BASE_URL.to_owned());
    let hf_token = document.hf.token.filter(|token| !token.trim().is_empty());
    let folders = Folders::checked(
        document.local.cache_dir,
        document.local.model_storage_dir,
        document.hf.cache_dir,
        document.local.scan_dirs.as_ref(),
        &mut problems,
    );
    let timeouts = document.timeouts.checked(&mut problems);
    // A problem two checks both find is said once.
    problems.dedupe();
    let api_key = match server.api_key {
        Some(key) => Some(key),
        None if !key_written && problems.is_empty() => Some(own_key()?),
        None => None,
    };
    match (server.bind, api_key) {
        (Some(bind), Some(api_key)) if problems.is_empty() => Ok(Settings {
            bind,
            api_key,
            trust_loopback: server.trust_loopback,
            home_network: server.home_network,
            llama_server_path: llama_server_path.map(PathBuf::from),
            hf_base_url,
            hf_token,
            local_models: document.local_model,
            profiles: document.profile,
            load_stall_seconds: timeouts.load_stall,
            load_max_seconds: timeouts.load_max,
            keepalive_seconds: timeouts.keepalive,
            first_token_seconds: timeouts.first_token,
            stream_stall_seconds: timeouts.stream_stall,
            folders,
            embedding_model: document.local.embedding_model,
            request_limit: server.request_limit,
            notes,
            saved: store::Saved::default(),
            written,
        }),
        _ => Err(SettingsError::Invalid {
            path: path.to_path_buf(),
            problems,
        }),
    }
}

/// The document in `text`, read from `path`, once its references are
/// resolved through `var` and every key is checked ([`schema`], [`rules`],
/// [`model_edits`] against `on_disk`, [`model_paths`]), adding to the problems and notes;
/// also whether `[server] api_key` was written at all, and the file as
/// written.
fn checked_document(
    path: &Path,
    text: &str,
    var: &dyn Fn(&str) -> Option<String>,
    (problems, notes): (&mut Problems, &mut Vec<String>),
    on_disk: Option<&toml::Table>,
) -> Result<(Document, bool, view::Written), SettingsError> {
    let syntax = |message: String, span: Option<std::ops::Range<usize>>| {
        let message = hide::hide_written_keys(message.trim(), text);
        let message = match span {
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
    };
    let mut table: toml::Table =
        toml::from_str(text).map_err(|error| syntax(error.message().to_owned(), error.span()))?;
    let written = view::Written::new(table.clone());
    expand::expand(&mut table, var, problems);
    let key_written = table
        .get("server")
        .and_then(toml::Value::as_table)
        .is_some_and(|server| server.contains_key("api_key"));
    let kept = schema::check(&mut table, problems, notes);
    rules::check(&table, &kept, problems);
    model_edits::check(&table, on_disk, &kept, problems);
    let document: Document = toml::Value::Table(table)
        .try_into()
        .map_err(|error: toml::de::Error| syntax(error.message().to_owned(), None))?;
    model_paths::check(&document.local_model, &kept, problems, notes);
    Ok((document, key_written, written))
}

#[cfg(test)]
#[path = "settings-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "settings/checks-tests.rs"]
mod checks_tests;
