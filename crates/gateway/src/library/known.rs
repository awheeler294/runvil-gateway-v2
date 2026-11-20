//! The local models as the library knows them: the `[[local_model]]`
//! entries, then the downloads in the models folder ([`super::found`]),
//! each once (S-19.3).

use std::path::{Path, PathBuf};

use super::found::{self, Version};
use super::hide::is_location;
use crate::download::pick;
use crate::settings::LocalModel;

/// A local model as the library knows it.
#[derive(Debug, Clone)]
pub(super) struct Known {
    pub(super) name: String,
    pub(super) title: String,
    pub(super) author: String,
    /// The library's `quant` (S-9.7).
    pub(super) quant: String,
    /// `org/repo:QUANT`, for a model from Hugging Face.
    pub(super) repo: Option<String>,
    /// The `QUANT` of an `org/repo:QUANT` source.
    pub(super) source_quant: Option<String>,
    /// Its files, model files first, when every one is on disk.
    pub(super) files: Option<Vec<PathBuf>>,
    pub(super) size: u64,
    pub(super) location: Option<&'static str>,
    pub(super) removable: bool,
    pub(super) added_by: &'static str,
    /// It has a vision part (S-9.16).
    pub(super) vision: bool,
    /// The entry's context, for a `[[local_model]]`.
    pub(super) context: Option<u32>,
}

/// `path`'s file name without a final `.gguf` (any letter case).
pub(super) fn file_title(path: &str) -> String {
    let last = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match last.len().checked_sub(5) {
        Some(at)
            if last
                .get(at..)
                .is_some_and(|end| end.eq_ignore_ascii_case(".gguf")) =>
        {
            last.get(..at).unwrap_or_default().to_owned()
        }
        _ => last.to_owned(),
    }
}

/// `path` written one way, without asking the disk: `\` read as `/`,
/// repeated separators, `.` parts and trailing separators removed, `..`
/// taking away the part before it, and in lower case on Windows.
pub(super) fn normalised(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let start = if text.starts_with("//") {
        "//"
    } else if text.starts_with('/') {
        "/"
    } else {
        ""
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                // A drive (`C:`) is never taken away.
                if parts.len() > 1 || parts.first().is_some_and(|first| !first.ends_with(':')) {
                    parts.pop();
                }
            }
            other => parts.push(other),
        }
    }
    let joined = format!("{start}{}", parts.join("/"));
    if cfg!(windows) {
        joined.to_lowercase()
    } else {
        joined
    }
}

/// A `[[local_model]]` entry as the library knows it; with `look`, its
/// files are looked for on disk, else it reads as not downloaded.
pub(super) fn entry(models_dir: &Path, model: &LocalModel, look: bool) -> Known {
    let source = model.source.as_str();
    let mut known = Known {
        name: model.name.clone(),
        title: file_title(source),
        author: "local file".to_owned(),
        quant: "GGUF".to_owned(),
        repo: None,
        source_quant: None,
        files: None,
        size: 0,
        location: None,
        removable: false,
        added_by: "config",
        vision: false,
        context: model.context,
    };
    let is_link = source.starts_with("https://") || source.starts_with("http://");
    if is_link {
        return known;
    }
    if is_location(source) || source.to_ascii_lowercase().ends_with(".gguf") {
        let file = PathBuf::from(source);
        if look
            && let Ok(meta) = std::fs::metadata(&file)
            && meta.is_file()
        {
            known.size = meta.len();
            let inside = normalised(&file).starts_with(&format!("{}/", normalised(models_dir)));
            known.location = Some(if inside { "gateway" } else { "path" });
            known.files = Some(vec![file]);
        }
        return known;
    }
    let Ok(parsed) = pick::parse_source(source) else {
        known.title.clone_from(&model.name);
        return known;
    };
    known.title.clone_from(&parsed.repo);
    known.author.clone_from(&parsed.org);
    known.quant.clone_from(&parsed.quant);
    known.repo = Some(source.to_owned());
    known.source_quant = Some(parsed.quant.clone());
    let version = look
        .then(|| found::version(models_dir, &parsed.org, &parsed.repo, &parsed.quant))
        .flatten();
    if let Some(version) = version {
        known.size = version.size;
        known.location = Some("gateway");
        known.removable = true;
        known.vision = version.projector.is_some();
        known.files = Some(version.all_files());
    }
    known
}

/// A downloaded version as the library knows it.
fn download(version: &Version) -> Known {
    Known {
        name: version.name(),
        title: version.repo.clone(),
        author: version.org.clone(),
        quant: version.quant.clone(),
        repo: Some(version.name()),
        source_quant: Some(version.quant.clone()),
        files: Some(version.all_files()),
        size: version.size,
        location: Some("gateway"),
        removable: true,
        added_by: "download",
        vision: version.projector.is_some(),
        context: None,
    }
}

/// The `[[local_model]]` entries, without looking at the disk.
pub(super) fn settings_only(models_dir: &Path, local_models: &[LocalModel]) -> Vec<Known> {
    local_models
        .iter()
        .map(|model| entry(models_dir, model, false))
        .collect()
}

/// Every local model, in the library's order, read from the disk now.
pub(super) fn scan(models_dir: &Path, local_models: &[LocalModel]) -> Vec<Known> {
    let mut known: Vec<Known> = local_models
        .iter()
        .map(|model| entry(models_dir, model, true))
        .collect();
    let entry_files: Vec<String> = known
        .iter()
        .flat_map(|entry| entry.files.iter().flatten())
        .map(|file| normalised(file))
        .collect();
    for version in found::downloads(models_dir) {
        let name = version.name();
        let taken = known.iter().any(|other| other.name == name)
            || local_models
                .iter()
                .any(|model| model.source.eq_ignore_ascii_case(&name))
            || version
                .all_files()
                .iter()
                .any(|file| entry_files.contains(&normalised(file)));
        if !taken {
            known.push(download(&version));
        }
    }
    known
}
