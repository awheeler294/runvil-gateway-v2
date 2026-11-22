//! Hidden models (S-19.5): helper models that other features download are
//! left out of everything found on disk; `[[local_model]]` entries are
//! never hidden. (Named so it is not confused with [`crate::library::hide`],
//! which hides paths from programs holding the key.)
//!
//! A found model is hidden when its name, its repo (for a version found by
//! its repo), its file's path or its snapshot folder matches:
//! - **a hidden repo**, compared whole and ignoring letter case, for a
//!   value shaped `owner/name` (a letter or digit first, then letters,
//!   digits, `_`, `.`, `-`);
//! - **for any other value** (a path; `\` read as `/`, letter case
//!   ignored): its last part is `stories260k.gguf`; its last part is
//!   `bge-small-en-v1.5` or starts with it followed by `-`, `_` or `.`; one
//!   of its parts is `models--<owner>--<name>` of a hidden repo, or two
//!   parts in a row are a hidden repo's owner and name;
//! - or the file's own folder, or the `snapshots/*` folders of a cache
//!   repo, hold a `config.json` (at most [`CONFIG_BYTES`] read) whose
//!   `model_type` is `whisper` or whose `architectures` include
//!   `WhisperForConditionalGeneration` ([`Check`]).
//!
//! The hidden repos are SPEC's list, REQUIREMENTS.md's R-67 (which holds
//! R-63's default embedding model and its GGUF repo), and the embedding
//! model in use (`[local] embedding_model`, its name without `:QUANT`) with
//! its GGUF repo (S-15.36). A `config.json` that is a link is judged by its
//! target's text before it is followed ([`super::links`]).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use super::links::{followable, is_real_folder};

/// The most bytes of a `config.json` read (S-19.5).
pub(crate) const CONFIG_BYTES: u64 = 4 * 1024 * 1024;

/// The 32 repos SPEC.md S-19.5 names, separated by white space (one text,
/// so no string here looks like a route path to the route check).
const SPEC_REPOS: &str = "
    ggml-org/models
    audio-cpp/audio.cpp-GGUF
    convaiinnovations/laya
    Cloudflare/clef-flash
    Cloudflare/clef
    mlx-community/clef-omni-8bit
    ggml-org/Kev-0.8B-GGUF
    ggml-org/Kev-4B-GGUF
    ggml-org/Kev-9B-GGUF
    ggml-org/lev-GGUF
    ggml-org/Bespoke-Nimble-9B-v3-GGUF
    ggml-org/OpenJev-GGUF
    ggml-org/Laya-GGUF
    ggml-org/Julia-1-GGUF
    LiquidAI/d1-omni-600M-GGUF
    LiquidAI/d1-2B-GGUF
    LiquidAI/d1-Omni-2B-GGUF
    LiquidAI/d1-3B-GGUF
    nativ-community/decider-2b
    ggml-org/Clef-Flash-GGUF
    ggml-org/Clef-GGUF
    SupersonicLabs/Julia-1
    interfaze-ai/lev
    jaredpalmer/kev-0.8b
    jaredpalmer/kev-4b
    jaredpalmer/kev-9b
    bespokelabs/Bespoke-Nimble-9B-v3
    openjev/openjev-MLX
    LiquidAI/d1-omni-600M-MLX-8bit
    LiquidAI/d1-2B-MLX-8bit
    LiquidAI/d1-Omni-2B-MLX-8bit
    LiquidAI/d1-3B-MLX-8bit
";

/// The 14 repos REQUIREMENTS.md R-67 names (R-63's two among them),
/// separated by white space.
const REQUIREMENTS_REPOS: &str = "
    unsloth/bge-small-en-v1.5
    unsloth/bge-small-en-v1.5-GGUF
    unsloth/whisper-tiny
    unsloth/whisper-base
    unsloth/whisper-small
    unsloth/whisper-large-v3-turbo
    unsloth/whisper-large-v3
    unslothai/whisper-tiny-GGUF
    unslothai/whisper-base-GGUF
    unslothai/whisper-small-GGUF
    unslothai/whisper-large-v3-turbo-GGUF
    unslothai/whisper-large-v3-GGUF
    unslothai/Qwen3-ASR-0.6B-GGUF
    unslothai/Qwen3-ASR-1.7B-GGUF
";

/// The repos and names that hide a found model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hidden {
    /// Every hidden repo, `owner/name` in lower case.
    repos: HashSet<String>,
}

impl Default for Hidden {
    fn default() -> Self {
        Self::new(None)
    }
}

/// Whether `part` is shaped as one half of `owner/name`: a letter or digit
/// first, then letters, digits, `_`, `.` and `-`.
fn shaped_part(part: &str) -> bool {
    let mut bytes = part.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric())
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
}

/// Whether `value` is shaped `owner/name` (S-19.5).
fn shaped(value: &str) -> bool {
    value
        .split_once('/')
        .is_some_and(|(owner, name)| shaped_part(owner) && shaped_part(name))
}

/// The GGUF repo of the embedding model named `name` (without `:QUANT`,
/// S-15.36): the name itself when it holds `gguf` as a whole word (split at
/// anything not a letter or digit, any letter case), else `<name>-GGUF`.
fn gguf_repo(name: &str) -> String {
    let holds = name
        .split(|letter: char| !letter.is_ascii_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("gguf"));
    if holds {
        name.to_owned()
    } else {
        format!("{name}-GGUF")
    }
}

/// Whether the last part of a path, in lower case, is `bge-small-en-v1.5`
/// or starts with it followed by `-`, `_` or `.`.
fn is_bge(last: &str) -> bool {
    last.strip_prefix("bge-small-en-v1.5")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', '_', '.']))
}

impl Hidden {
    /// The hidden repos, with the embedding model `embedding_model` in use
    /// (`[local] embedding_model`; left out or blank, the built-in default,
    /// whose repos R-67 already holds).
    pub(crate) fn new(embedding_model: Option<&str>) -> Self {
        let mut repos: HashSet<String> = SPEC_REPOS
            .split_whitespace()
            .chain(REQUIREMENTS_REPOS.split_whitespace())
            .map(str::to_ascii_lowercase)
            .collect();
        if let Some(name) = embedding_model
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            let name = name.rsplit_once(':').map_or(name, |(name, _)| name);
            repos.insert(name.to_lowercase());
            repos.insert(gguf_repo(name).to_lowercase());
        }
        Self { repos }
    }

    /// Whether `owner/name`, in lower case, is a hidden repo.
    fn is_repo(&self, lower: &str) -> bool {
        self.repos.contains(lower)
    }

    /// Whether `value`, a name, repo or path, matches by its text (S-19.5's
    /// first two rules).
    pub(crate) fn matches(&self, value: &str) -> bool {
        if shaped(value) {
            return self.is_repo(&value.to_lowercase());
        }
        let lower = value.replace('\\', "/").to_lowercase();
        let parts: Vec<&str> = lower.split('/').filter(|part| !part.is_empty()).collect();
        let last = parts.last().copied().unwrap_or_default();
        last == "stories260k.gguf"
            || is_bge(last)
            || parts.iter().any(|part| {
                part.strip_prefix("models--")
                    .is_some_and(|rest| self.is_repo(&rest.replace("--", "/")))
            })
            || parts.windows(2).any(|pair| self.is_repo(&pair.join("/")))
    }
}

/// Whether `folder` holds a `config.json` naming Whisper (S-19.5): at most
/// [`CONFIG_BYTES`] read, a link judged before it is followed.
pub(crate) fn whisper_config(folder: &Path) -> bool {
    let file = folder.join("config.json");
    // Every link on the way judged before anything is followed.
    if !followable(&file) || !fs::metadata(&file).is_ok_and(|meta| meta.is_file()) {
        return false;
    }
    let mut bytes = Vec::new();
    let read =
        fs::File::open(&file).and_then(|opened| opened.take(CONFIG_BYTES).read_to_end(&mut bytes));
    if read.is_err() {
        return false;
    }
    let Ok(config) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    config.get("model_type").and_then(serde_json::Value::as_str) == Some("whisper")
        || config
            .get("architectures")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|names| {
                names
                    .iter()
                    .any(|name| name.as_str() == Some("WhisperForConditionalGeneration"))
            })
}

/// One model found on disk, as S-19.5 looks at it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Candidate<'a> {
    /// Its name (S-9.8).
    pub(crate) name: &'a str,
    /// Its repo, `owner/name`, for a version found by its repo.
    pub(crate) repo: Option<&'a str>,
    /// Its file: its first model file.
    pub(crate) file: Option<&'a Path>,
    /// Its snapshot folder, for a version in a Hugging Face cache.
    pub(crate) snapshot: Option<&'a Path>,
}

/// S-19.5 for the models of one update, each folder's `config.json` read
/// once.
#[derive(Debug)]
pub(crate) struct Check<'a> {
    hidden: &'a Hidden,
    whisper: HashMap<PathBuf, bool>,
}

impl<'a> Check<'a> {
    /// A check with the hidden repos `hidden`.
    pub(crate) fn new(hidden: &'a Hidden) -> Self {
        Self {
            hidden,
            whisper: HashMap::new(),
        }
    }

    /// Whether `folder` holds a Whisper `config.json`, read once.
    fn whisper(&mut self, folder: &Path) -> bool {
        if let Some(known) = self.whisper.get(folder) {
            return *known;
        }
        let found = whisper_config(folder);
        self.whisper.insert(folder.to_path_buf(), found);
        found
    }

    /// Whether `model` is hidden (S-19.5).
    pub(crate) fn hides(&mut self, model: Candidate<'_>) -> bool {
        let file_text = model.file.map(|file| file.to_string_lossy().into_owned());
        let snapshot_text = model
            .snapshot
            .map(|folder| folder.to_string_lossy().into_owned());
        let by_text = [
            Some(model.name),
            model.repo,
            file_text.as_deref(),
            snapshot_text.as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|value| self.hidden.matches(value));
        if by_text {
            return true;
        }
        if let Some(folder) = model.file.and_then(Path::parent)
            && self.whisper(folder)
        {
            return true;
        }
        // Every snapshot of the cache repo (`<repo>/snapshots/*`).
        // A `snapshots` folder that is a link or junction is never entered;
        // nor is a snapshot that is one (its entry is then not a folder).
        let snapshots = model
            .snapshot
            .and_then(Path::parent)
            .filter(|snapshots| is_real_folder(snapshots));
        let folders: Vec<PathBuf> = snapshots
            .and_then(|snapshots| fs::read_dir(snapshots).ok())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .collect();
        folders.iter().any(|folder| self.whisper(folder))
    }
}

#[cfg(test)]
#[path = "hidden-tests.rs"]
mod tests;
